//! Armour and penetration, in millimetres of steel: what each vehicle is made of, plate by plate, and
//! what each round can go through.
//!
//! A vehicle's `Armor` is a list of plates. A shot that meets the vehicle is matched to the first plate
//! whose solid, face and region it struck (so the small, special plates — a driver's visor slit, a
//! mantlet, an engine grille — come before the plain faces). The plate's thickness over the cosine of
//! the angle the shot meets it at (its slope included) is what the round has to get through. The server
//! judges it (`crates/server/src/mechanics/armor.rs`).

/// The faces of a solid, in the vehicle's frame (+X right, +Y up, -Z forward).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Front,
    Side,
    Back,
    Top,
    Belly,
}

impl Zone {
    /// The face a hull-frame outward `normal` is on: the axis it is most along.
    pub fn of(normal: [f32; 3]) -> Zone {
        let [x, y, z] = normal;
        if y.abs() >= x.abs() && y.abs() >= z.abs() {
            if y >= 0.0 { Zone::Top } else { Zone::Belly }
        } else if z.abs() >= x.abs() {
            if z < 0.0 { Zone::Front } else { Zone::Back }
        } else {
            Zone::Side
        }
    }
}

/// Which of a vehicle's solids a plate is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum On {
    /// The hull box.
    Hull,
    /// `spec.solids[i]`: a turret, a casemate, a shield.
    Solid(u8),
    /// Any of them.
    Any,
}

/// An axis-aligned box in the vehicle's frame: a centre and half extents, metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Box3 {
    pub centre: [f32; 3],
    pub half: [f32; 3],
}

impl Box3 {
    pub const fn new(centre: [f32; 3], half: [f32; 3]) -> Box3 {
        Box3 { centre, half }
    }

    /// Whether `point` is inside it, or within `margin` of it.
    pub fn holds(&self, point: [f32; 3], margin: f32) -> bool {
        (0..3).all(|i| (point[i] - self.centre[i]).abs() <= self.half[i] + margin)
    }
}

/// One plate of a vehicle's armour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plate {
    pub name: &'static str,
    pub on: On,
    /// The face it covers; `None` for every face (a turret drum, a shield).
    pub face: Option<Zone>,
    /// Only where the shot lands in this box (a slit, a mantlet); `None` for the whole face.
    pub region: Option<Box3>,
    /// Thickness, millimetres.
    pub mm: f32,
    /// How far it leans back from square to its face, degrees: it turns the plate's normal up, so a
    /// level shot meets it at that angle. For a plate on an upright solid (a turret's drum); a hull
    /// with a `Spec::profile` slopes as it is drawn and needs none.
    pub slope: f32,
    /// Incidence beyond which a round glances off, degrees (unless it overmatches the plate).
    pub ricochet: f32,
    /// A gap rather than a plate: a visor or a vision slit. A round goes straight through it, and no
    /// fragments come with it.
    pub slit: bool,
    /// The way it looks out: its face, even when it can be struck from any (a shield's sight gap).
    pub towards: Zone,
    /// Glass, a slit as far as a round goes: it goes straight through and the glass breaks, but the
    /// vehicle itself takes no harm and is not told of it as a slit.
    pub glass: bool,
    /// How many times over a round that gets through it hurts the vehicle: 1 for a plate, more for a
    /// weak spot, such as the Skua's canopy, behind which it is open to harm.
    pub weak: f32,
}

impl Plate {
    /// A plain plate of `mm` on a whole `face` of the hull.
    pub const fn hull(name: &'static str, face: Zone, mm: f32) -> Plate {
        Plate { name, on: On::Hull, face: Some(face), region: None, mm, slope: 0.0, ricochet: 75.0, slit: false, towards: face, glass: false, weak: 1.0 }
    }

    /// The same plate on solid `index` instead.
    pub const fn on(self, index: u8) -> Plate {
        Plate { on: On::Solid(index), ..self }
    }

    /// The same plate on whichever solid is struck: for a kind shot at its `Role::Hit` solids, which
    /// are matched by their own index, not as the hull.
    pub const fn anywhere(self) -> Plate {
        Plate { on: On::Any, ..self }
    }

    /// The same plate on every face.
    pub const fn all_round(self) -> Plate {
        Plate { face: None, ..self }
    }

    pub const fn sloped(self, slope: f32) -> Plate {
        Plate { slope, ..self }
    }

    pub const fn glances(self, ricochet: f32) -> Plate {
        Plate { ricochet, ..self }
    }

    pub const fn within(self, region: Box3) -> Plate {
        Plate { region: Some(region), ..self }
    }

    /// The same plate as a weak spot: a round that gets through it does `times` the harm.
    pub const fn weak(self, times: f32) -> Plate {
        Plate { weak: times, ..self }
    }

    /// A slit in `face` of the hull at `region`.
    pub const fn slit(name: &'static str, face: Zone, region: Box3) -> Plate {
        Plate { name, on: On::Hull, face: Some(face), region: Some(region), mm: 0.0, slope: 0.0, ricochet: 91.0, slit: true, towards: face, glass: false, weak: 1.0 }
    }

    /// Glass all round solid `index` (a car's cabin, its roof included): a round goes straight through
    /// it to whoever sits behind, breaking it, and does the car no harm.
    pub const fn glass(index: u8) -> Plate {
        Plate { name: "glass", on: On::Solid(index), face: None, region: None, mm: 0.0, slope: 0.0, ricochet: 91.0, slit: true, towards: Zone::Front, glass: true, weak: 1.0 }
    }

    /// The same plate looking out `towards` rather than square to its face: a visor in a sloping glacis,
    /// which is struck on the hull's top and looks ahead.
    pub const fn looks(self, towards: Zone) -> Plate {
        Plate { towards, ..self }
    }

    /// Whether a shot that struck solid `solid` (`None` the hull) on `face` at `point` meets this plate.
    pub fn covers(&self, solid: Option<u8>, face: Zone, point: [f32; 3]) -> bool {
        let on = match self.on {
            On::Any => true,
            On::Hull => solid.is_none(),
            On::Solid(i) => solid == Some(i),
        };
        // A little slack: the point is on the solid's surface, which a region's box is drawn around.
        on && self.face.is_none_or(|f| f == face) && self.region.is_none_or(|region| region.holds(point, 0.05))
    }
}

/// What a round does once it is through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PenKind {
    /// A plain bullet: it stops in what it meets.
    Ball,
    /// Armour-piercing: a solid shot or an AP bullet.
    Ap,
    /// High explosive: bursts on the plate. Even when it does not go through, the blast does a little.
    He,
}

/// How much steel a round goes through, millimetres: `near` at the muzzle, falling to `far` at `far_m`
/// metres and staying there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pen {
    pub near: f32,
    pub far: f32,
    pub far_m: f32,
    pub kind: PenKind,
    /// The round's calibre, millimetres: how big a hole it makes, and how much flies off the inside of it.
    pub calibre: f32,
}

impl Pen {
    /// Nothing at all: a bandage, a grenade (which hurts by its blast).
    pub const NONE: Pen = Pen { near: 0.0, far: 0.0, far_m: 1.0, kind: PenKind::Ball, calibre: 0.0 };

    pub const fn ball(near: f32, far: f32, far_m: f32, calibre: f32) -> Pen {
        Pen { near, far, far_m, kind: PenKind::Ball, calibre }
    }

    pub const fn ap(near: f32, far: f32, far_m: f32, calibre: f32) -> Pen {
        Pen { near, far, far_m, kind: PenKind::Ap, calibre }
    }

    pub const fn he(mm: f32, calibre: f32) -> Pen {
        Pen { near: mm, far: mm, far_m: 1.0, kind: PenKind::He, calibre }
    }

    /// Millimetres it goes through after `m` metres of flight.
    pub fn at(&self, m: f32) -> f32 {
        let along = (m / self.far_m.max(1e-3)).clamp(0.0, 1.0);
        self.near + (self.far - self.near) * along
    }
}

/// What is inside a vehicle, that a round which gets through can hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// Hurt, it gives less power and speed; gone, none.
    Engine,
    /// Gone, the tracks are not driven.
    Transmission,
    /// Outside the hull, on its flank: a shell that bursts on it or beside it breaks it, armour or not.
    /// Broken, it comes off: that side is not driven and the vehicle can hardly turn.
    TrackLeft,
    TrackRight,
    /// Gone, the gun cannot fire.
    Breech,
    /// Gone, it cooks off and the vehicle is wrecked.
    Ammo,
    /// Gone, it burns: the vehicle loses health until it is a wreck.
    Fuel,
    /// A plane's wings on one side, outside the fuselage: whatever strikes them hurts them. Hurt, they
    /// lift less and pull the plane over to that side; gone, they come off and the plane spins down.
    /// They have the tracks' slots, which a plane has no use for.
    WingLeft,
    WingRight,
    /// A walker's leg, outside its hull: whatever strikes it hurts it. Gone, it comes off and the walker
    /// topples. The tracks' slots too.
    LegLeft,
    LegRight,
    /// A helicopter's tail rotor, out on the boom: whatever strikes it hurts it. Hurt, it holds the hull
    /// against the main rotor with less to spare; gone, nothing does and the hull spins. The left track's slot.
    TailRotor,
    /// The occupant of seat `n`, who is hurt themselves.
    Crew(u8),
}

/// How many parts have a state (`Part::Crew` is a person's own health).
pub const PARTS: usize = 7;

impl Part {
    /// Its slot in a vehicle's part states; `None` for crew.
    pub const fn slot(self) -> Option<usize> {
        Some(match self {
            Part::Engine => 0,
            Part::Transmission => 1,
            Part::TrackLeft | Part::WingLeft | Part::LegLeft | Part::TailRotor => 2,
            Part::TrackRight | Part::WingRight | Part::LegRight => 3,
            Part::Breech => 4,
            Part::Ammo => 5,
            Part::Fuel => 6,
            Part::Crew(_) => return None,
        })
    }

    /// Outside the armour: hit where the shot lands, whether or not it gets through.
    pub const fn outside(self) -> bool {
        matches!(self, Part::TrackLeft | Part::TrackRight) || self.frail()
    }

    /// Outside, and hurt by any round that strikes it for what it would do to the hull there, which it
    /// takes instead of the hull (a shell's splash that reaches the hull still hurts it), where a track
    /// only gives to a shell of 20 mm or more.
    pub const fn frail(self) -> bool {
        matches!(self, Part::WingLeft | Part::WingRight | Part::LegLeft | Part::LegRight | Part::TailRotor)
    }

    /// The side it is on, 0 left and 1 right, for a part that comes off with the vehicle's solids on that
    /// side (`Armor::sheds`).
    pub const fn side(self) -> Option<usize> {
        match self {
            Part::WingLeft | Part::LegLeft => Some(0),
            Part::WingRight | Part::LegRight => Some(1),
            _ => None,
        }
    }
}

/// A part, where it is (the vehicle's frame, the turret's turned to face ahead for one in the turret)
/// and how much it takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Module {
    pub part: Part,
    pub at: Box3,
    pub hp: u8,
    /// It turns with the turret, and goes with it.
    pub turret: bool,
    /// The road wheels a track runs under, as they are drawn: the Z of each, front first, metres, those of a
    /// rear car after the front one's. A shell that breaks the track can take them off (`DAMAGE_WHEELS_OFF`).
    /// Empty for every other part.
    pub wheels: &'static [f32],
}

impl Module {
    pub const fn new(part: Part, centre: [f32; 3], half: [f32; 3], hp: u8) -> Module {
        Module { part, at: Box3::new(centre, half), hp, turret: false, wheels: &[] }
    }

    pub const fn crew(seat: u8, centre: [f32; 3], half: [f32; 3]) -> Module {
        Module::new(Part::Crew(seat), centre, half, 0)
    }

    pub const fn in_turret(self) -> Module {
        Module { turret: true, ..self }
    }

    /// A track over the road wheels at `wheels`.
    pub const fn over(self, wheels: &'static [f32]) -> Module {
        Module { wheels, ..self }
    }
}

/// A part's state as the snapshot carries it: sound, hurt (half or less of its health left) or gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    Sound = 0,
    Hurt = 1,
    Gone = 2,
}

impl State {
    /// The state of a part with `hp` of its `full` left.
    pub fn of(hp: u8, full: u8) -> State {
        if hp == 0 {
            State::Gone
        } else if u16::from(hp) * 2 <= u16::from(full) {
            State::Hurt
        } else {
            State::Sound
        }
    }
}

/// Part states two bits each, in slot order, in the two bytes the snapshot carries them in
/// (`DAMAGE_PARTS`).
pub fn pack(states: [State; PARTS]) -> [u8; 2] {
    let bits = states.iter().enumerate().fold(0u16, |bits, (slot, &state)| bits | (state as u16) << (2 * slot));
    bits.to_le_bytes()
}

pub fn unpack(bytes: [u8; 2]) -> [State; PARTS] {
    let bits = u16::from_le_bytes(bytes);
    std::array::from_fn(|slot| match (bits >> (2 * slot)) & 3 {
        0 => State::Sound,
        1 => State::Hurt,
        _ => State::Gone,
    })
}

/// A vehicle's armour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Armor {
    /// Matched in order: the first that covers where a shot landed is the one it meets.
    pub plates: &'static [Plate],
    /// What is inside, which a round that gets through goes on to hit.
    pub modules: &'static [Module],
    /// Canvas and wood, which a machine gun's rounds tear through: they deal their `plane` damage.
    pub canvas: bool,
}

/// Unarmoured: a sheet of something everywhere, which any round goes through.
const fn skin(name: &'static str, mm: f32, ricochet: f32) -> Plate {
    Plate { name, on: On::Any, face: None, region: None, mm, slope: 0.0, ricochet, slit: false, towards: Zone::Front, glass: false, weak: 1.0 }
}

/// A slit as the client draws it: a dark gap on the model, and a glint behind it while someone looks out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slit {
    pub centre: [f32; 3],
    pub half: [f32; 3],
    /// Out of it, a unit axis in the hull frame.
    pub out: [f32; 3],
    /// On the turret, placed as it is at yaw 0 and turned about `pivot` with it.
    pub turret: bool,
    pub pivot: [f32; 3],
    /// The seat that looks out of it: the nearest crew member's.
    pub seat: Option<u8>,
}

impl Armor {
    /// Its slits, on a kind whose extra solids are `solids`.
    pub fn slits(&self, solids: &'static [crate::vehicles::Solid]) -> impl Iterator<Item = Slit> + '_ {
        self.plates.iter().filter(|plate| plate.slit).filter_map(move |plate| {
            let region = plate.region?;
            let solid = match plate.on {
                On::Solid(index) => solids.get(index as usize),
                _ => None,
            };
            let pivot = solid.map_or([0.0; 3], |solid| solid.at);
            let side = if region.centre[0] < pivot[0] { -1.0 } else { 1.0 };
            let out = match plate.towards {
                Zone::Front => [0.0, 0.0, -1.0],
                Zone::Back => [0.0, 0.0, 1.0],
                Zone::Side => [side, 0.0, 0.0],
                Zone::Top => [0.0, 1.0, 0.0],
                Zone::Belly => [0.0, -1.0, 0.0],
            };
            let gap = |at: [f32; 3]| (0..3).map(|i| (at[i] - region.centre[i]).powi(2)).sum::<f32>();
            let seat = self
                .modules
                .iter()
                .filter_map(|module| match module.part {
                    Part::Crew(seat) => Some((seat, gap(module.at.centre))),
                    _ => None,
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(seat, _)| seat);
            let turret = solid.is_some_and(|solid| solid.role == crate::vehicles::Role::Turret);
            Some(Slit { centre: region.centre, half: region.half, out, turret, pivot, seat })
        })
    }

    /// The plate a shot that struck solid `solid` (`None` the hull) on `face` at `point` meets, if any.
    pub fn plate(&self, solid: Option<u8>, face: Zone, point: [f32; 3]) -> Option<&'static Plate> {
        self.plates.iter().find(|plate| plate.covers(solid, face, point))
    }

    /// The part in `slot`, if it has one.
    pub fn module(&self, slot: usize) -> Option<&'static Module> {
        self.modules.iter().find(|module| module.part.slot() == Some(slot))
    }

    /// The role of the solids that come off with a part on one side (`Part::side`): a plane's wings, a
    /// walker's legs. A solid of that role on the left of the middle goes with the left part, one on the
    /// right with the right.
    pub fn sheds(&self) -> Option<crate::vehicles::Role> {
        self.modules.iter().find_map(|module| match module.part {
            Part::WingLeft | Part::WingRight => Some(crate::vehicles::Role::Wings),
            Part::LegLeft | Part::LegRight => Some(crate::vehicles::Role::Part),
            _ => None,
        })
    }

    /// Whether it is proof against small arms and splash: its thinnest plate (slits and weak spots aside)
    /// is at least `ARMOURED_MM` thick.
    pub fn armoured(&self) -> bool {
        self.plates.iter().filter(|plate| !plate.slit && plate.weak <= 1.0).all(|plate| plate.mm >= ARMOURED_MM) && !self.plates.is_empty()
    }
}

/// A vehicle whose every plate is at least this thick shrugs off splash.
pub const ARMOURED_MM: f32 = 8.0;

/// A car's pressed steel: any bullet goes through, and only the most grazing glances off.
pub const SHEET: Armor = Armor { plates: &[skin("body", 1.5, 82.0)], modules: &[], canvas: false };
/// A car with a cabin (`spec.solids[0]`, a `Solid::cabin`): glass all round it, and pressed steel below.
pub const GLAZED: Armor = Armor { plates: &[Plate::glass(0), skin("body", 1.5, 82.0)], modules: &[], canvas: false };
/// A helicopter's or a walker's light alloy skin: a little more than a car's.
pub const ALLOY: Armor = Armor { plates: &[skin("skin", 3.0, 82.0)], modules: &[], canvas: false };
/// Canvas and wood: nothing glances off.
pub const SOFT: Armor = Armor { plates: &[skin("canvas", 0.0, 91.0)], modules: &[], canvas: true };

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn part_states_pack_into_two_bytes_and_back() {
        let states = [State::Gone, State::Sound, State::Hurt, State::Sound, State::Sound, State::Hurt, State::Gone];
        assert_eq!(unpack(pack(states)), states);
        assert_eq!(pack([State::Sound; PARTS]), [0, 0]);
        assert_eq!(State::of(50, 100), State::Hurt);
        assert_eq!(State::of(51, 100), State::Sound);
    }

    #[test]
    fn faces_are_found_by_the_normals_main_axis() {
        assert_eq!(Zone::of([0.0, 0.0, -1.0]), Zone::Front);
        assert_eq!(Zone::of([0.0, 0.0, 1.0]), Zone::Back);
        assert_eq!(Zone::of([-0.9, 0.1, 0.2]), Zone::Side);
        assert_eq!(Zone::of([0.1, 0.9, 0.2]), Zone::Top);
        assert_eq!(Zone::of([0.1, -0.9, 0.2]), Zone::Belly);
    }

    #[test]
    fn penetration_falls_off_with_range_and_then_holds() {
        let pen = Pen::ap(90.0, 70.0, 500.0, 75.0);
        assert_eq!(pen.at(0.0), 90.0);
        assert_eq!(pen.at(250.0), 80.0);
        assert_eq!(pen.at(2000.0), 70.0);
    }

    #[test]
    fn the_first_plate_that_covers_a_point_is_the_one_met() {
        const SLIT: Box3 = Box3::new([0.4, 0.3, -2.6], [0.15, 0.04, 0.1]);
        const ARMOR: Armor = Armor { plates: &[Plate::slit("visor", Zone::Front, SLIT), Plate::hull("front", Zone::Front, 50.0)], modules: &[], canvas: false };
        assert!(ARMOR.plate(None, Zone::Front, [0.4, 0.3, -2.6]).unwrap().slit);
        assert_eq!(ARMOR.plate(None, Zone::Front, [0.0, 0.0, -2.6]).unwrap().name, "front");
        assert!(ARMOR.plate(None, Zone::Side, [1.0, 0.0, 0.0]).is_none());
        assert!(ARMOR.plate(Some(0), Zone::Front, [0.4, 0.3, -2.6]).is_none(), "the hull's plates are not the turret's");
    }
}
