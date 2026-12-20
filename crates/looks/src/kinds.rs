//! What each vehicle kind looks like beyond its model: the paint it wears, how its gun runs back when
//! it fires and how its shot looks at the muzzle, where its crew's heads show in their hatches, and
//! whether it has lamps. Every kind in `shared::vehicles::VEHICLES` has a row in [`KINDS`].

use crate::muzzles::{self, Muzzle};
use crate::spin::{LOITER_PROP, PLANE_PROP, Prop, RAFT_PROP, Rotor, SUBMARINE_SCREW};
use crate::tracks::{self, Tracks};
use crate::weathering::{self, Weathering};
use shared::consts::*;
use shared::vehicles::air_ambulance::AIR_AMBULANCE_LAMP;
use shared::vehicles::heli::HELI_LAMP;
use shared::vehicles::police_heli::POLICE_HELI_LAMP;

/// What a kind's paint is. Which of its colours a vehicle wears goes by its entity id, so two of a kind
/// side by side are told apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paint {
    /// Drawn in its model's own colours.
    Modelled,
    /// One coat over the model's `paint` material, sRGB (0xrrggbb).
    Coats(&'static [u32]),
    /// Camouflage: a base coat and three colours laid over it in hard-edged splinters, as the Swedish
    /// M90, sRGB. The browser draws the splinters (`render/camo.ts`); the Quest has no camouflage yet
    /// and draws these as modelled.
    Camo(&'static [[u32; 4]]),
    /// A Titan's armour colour and the colour of what shows under it, sRGB. The Quest paints the armour
    /// alone.
    Pairs(&'static [[u32; 2]]),
}

impl Paint {
    /// The one coat vehicle `id` wears where a client paints a single colour, or `None` for one drawn
    /// as modelled: a coat, the armour colour of a pair, and none for camouflage.
    pub fn coat(&self, id: u32) -> Option<u32> {
        let pick = |count: usize| id as usize % count;
        match self {
            Paint::Coats(coats) if !coats.is_empty() => Some(coats[pick(coats.len())]),
            Paint::Pairs(pairs) if !pairs.is_empty() => Some(pairs[pick(pairs.len())][0]),
            _ => None,
        }
    }
}

/// How a kind's main gun runs back on its slide when it fires and is pushed home again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slide {
    /// How far back the gun is at the shot, metres.
    pub stroke: f32,
    /// How long it takes to come home, seconds.
    pub seconds: f32,
    /// Whether it comes home fast at first and slower at the end, as a cannon on its recuperator
    /// does (the square of the time left), or at one speed, as a machine gun's.
    pub eased: bool,
    /// Whether it runs back along its barrel's own line, however that is raised, or level in the
    /// frame of the turret it sits in.
    pub along: bool,
}

impl Slide {
    /// A cannon: run back `stroke` metres and eased home in 0.35 s.
    const fn cannon(stroke: f32) -> Option<Self> {
        Some(Self { stroke, seconds: 0.35, eased: true, along: false })
    }

    /// A machine gun: run back `stroke` metres and home at one speed in `seconds`.
    const fn gun(stroke: f32, seconds: f32) -> Option<Self> {
        Some(Self { stroke, seconds, eased: false, along: false })
    }

    /// How far back the gun is `since` seconds after its last round, metres.
    pub fn back(&self, since: f32) -> f32 {
        let left = (1.0 - since / self.seconds).clamp(0.0, 1.0);
        self.stroke * if self.eased { left * left } else { left }
    }
}

/// Where a helicopter's searchlight shines from and which way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Searchlight {
    /// A lamp fixed under the nose, its middle at `at` in the hull's frame, metres: the beam starts
    /// `ahead` metres before it, so it does not light the nose over it, dipped `dip` below the nose
    /// (a rise over a run of 1).
    Nose { at: [f32; 3], ahead: f32, dip: f32 },
}

/// How a vehicle kind is drawn, beyond its model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KindLook {
    pub kind: u8,
    pub paint: Paint,
    /// How its main gun runs back when it fires, or `None` for one that does not, or whose slide is
    /// drawn by the browser's own model of it (the towed guns, whose barrels run back inside their
    /// cradles).
    pub slide: Option<Slide>,
    /// Where the driver's head shows in their hatch, metres in the hull's frame, or `None` where the
    /// crew is not drawn in hatches.
    pub driver_head: Option<[f32; 3]>,
    /// Where the gunner's head shows in theirs, metres in the turret's frame, or `None` where the
    /// driver fires the gun.
    pub gunner_head: Option<[f32; 3]>,
    /// Whether it has lamps its driver can switch on: not the towed and fixed guns, munitions in
    /// flight or the hen.
    pub lamps: bool,
    /// How a shot of the gun it counts in its `turret` looks at the muzzle, or `None` for a kind with
    /// none, or whose gun is not seen to fire (the hen's eyes charge).
    pub gun: Option<&'static Muzzle>,
    /// How wide a mark each of its tyres or tracks leaves on the ground, metres (`looks::tyres`).
    pub marks: f32,
    /// How its rotors turn, for a helicopter (`looks::spin`).
    pub rotor: Option<Rotor>,
    /// How its propeller or screw turns, for a kind whose model has one (`prop`): a plane, a
    /// submarine, a raft's outboard and a loitering drone (`looks::spin`).
    pub prop: Option<Prop>,
    /// Its searchlight, for a helicopter: its lamps' beam, where other kinds have headlights.
    pub searchlight: Option<Searchlight>,
    /// Its seats inside a closed hull, cabin or cockpit, a bit each by the seat's index: from them the
    /// world outside is heard muffled.
    pub enclosed: u32,
    /// How worn its armour looks (`looks::weathering`), or `None` for one drawn clean.
    pub weathering: Option<Weathering>,
    /// What its tracks' links look like (`looks::tracks`), or `None` for a kind that runs on none.
    pub tracks: Option<&'static Tracks>,
}

/// None of a kind's seats is closed in.
const OPEN: u32 = 0;
/// Its first seat alone is: the pilot of a helicopter whose crew sit by an open door or hatch.
const DRIVER: u32 = 1;
/// Its driver's and its gunner's seats, the first two: a tank's, whose third rides on the roof.
const CREW: u32 = 0b11;
/// Every seat of it.
const EVERY: u32 = u32::MAX;

impl KindLook {
    /// As it is, its turret's gun going off as `gun` does.
    const fn firing(self, gun: &'static Muzzle) -> Self {
        Self { gun: Some(gun), ..self }
    }

    /// As it is, its tyres or tracks leaving marks `marks` metres wide.
    const fn marking(self, marks: f32) -> Self {
        Self { marks, ..self }
    }

    /// As it is, with the seats `enclosed` closed in.
    const fn closed(self, enclosed: u32) -> Self {
        Self { enclosed, ..self }
    }

    /// As it is, on tracks whose links look like `tracks`.
    const fn tracked(self, tracks: &'static Tracks) -> Self {
        Self { tracks: Some(tracks), ..self }
    }

    /// As it is, worn by its service in the field (`looks::weathering`).
    const fn weathered(self) -> Self {
        Self { weathering: Some(weathering::IN_SERVICE), ..self }
    }

    /// As it is, a helicopter whose rotors turn as `rotor` says, with `searchlight`.
    const fn flying(self, rotor: Rotor, searchlight: Searchlight) -> Self {
        Self { rotor: Some(rotor), searchlight: Some(searchlight), ..self }
    }

    /// As it is, its propeller or screw turning as `prop` says.
    const fn propelled(self, prop: Prop) -> Self {
        Self { prop: Some(prop), ..self }
    }

    /// Whether seat `seat` of it is closed in.
    pub fn enclosed(&self, seat: u8) -> bool {
        seat < 32 && self.enclosed & (1 << seat) != 0
    }
}

/// The paints of a car whose own kind names none: bright colours handed out by id.
pub const BODY_COLOURS: &[u32] = &[0xff9f1c, 0x2ec4b6, 0xe71d36, 0x5aa9e6, 0xb5e48c, 0xf15bb5, 0xffd23f, 0x9d4edd];

/// Every tank's camouflage, the Swedish M90: a light olive base under khaki, dark green and a violet
/// black, laid on in that order. One fresh, one sun-faded and one dusty.
const TANK_CAMO: &[[u32; 4]] = &[
    [0x7b7b3a, 0x9a9278, 0x4e5034, 0x3b3640],
    [0x82814f, 0xa29b84, 0x575a3e, 0x433f48],
    [0x88855d, 0xa9a189, 0x5e5f46, 0x4a464d],
];

/// The Skua's armour and trim, the same on the jet and on the robot it folds into.
const SKUA_PAINT: Paint = Paint::Pairs(&[[0x454d59, 0xa3231c], [0x2f3640, 0xc8861a], [0xcfc9b8, 0x1d1f24], [0x4d5540, 0x8a3a1e]]);

/// How wide the mark of a car's tyre is, metres, unless its row says otherwise.
const CAR_MARKS: f32 = 0.2;

/// A kind with no gun that slides, no hatches, lamps, and a car's tyres.
const fn plain(kind: u8, paint: Paint) -> KindLook {
    KindLook { kind, paint, slide: None, driver_head: None, gunner_head: None, lamps: true, gun: None, marks: CAR_MARKS, rotor: None, prop: None, searchlight: None, enclosed: OPEN, weathering: None, tracks: None }
}

/// A kind with lamps and a gun that slides.
const fn gunned(kind: u8, paint: Paint, slide: Option<Slide>) -> KindLook {
    KindLook { slide, ..plain(kind, paint) }
}

/// A kind with no lamps.
const fn unlit(kind: u8, paint: Paint) -> KindLook {
    KindLook { lamps: false, ..plain(kind, paint) }
}

/// A tank: camouflaged and weathered, its cannon on a slide, and its crew's heads in their hatches.
const fn tank(kind: u8, camo: &'static [[u32; 4]], stroke: f32, driver_head: Option<[f32; 3]>, gunner_head: Option<[f32; 3]>) -> KindLook {
    KindLook { kind, paint: Paint::Camo(camo), slide: Slide::cannon(stroke), driver_head, gunner_head, lamps: true, gun: Some(&muzzles::CANNON), marks: CAR_MARKS, rotor: None, prop: None, searchlight: None, enclosed: OPEN, weathering: Some(weathering::IN_SERVICE), tracks: None }
}

/// Every vehicle kind, in `VEHICLES`'s order.
pub const KINDS: &[KindLook] = &[
    // The Bronco's two-tones: tan, red, blue, brown and white over the tub.
    plain(KIND_JEEP, Paint::Coats(&[0xc79a5b, 0x9b2a22, 0x2d4a78, 0x5a3b26, 0xe8e2d2])).marking(0.32),
    // The driver's head shows in the hatch at the front left of the hull's roof; the gunner's in the
    // loader's hatch on the turret's left.
    tank(KIND_TANK, TANK_CAMO, 0.5, Some([-0.7, 0.75, -2.25]), Some([-0.5, 0.62, 0.35])).marking(0.6).closed(CREW).tracked(&tracks::CAST_STEEL),
    // Its searchlight is the lamp fixed under its nose.
    plain(KIND_HELI, Paint::Modelled).closed(EVERY).flying(Rotor { speed: 28.0, tail: 1.6 }, Searchlight::Nose { at: HELI_LAMP, ahead: 0.3, dip: 0.25 }),
    // Signal yellow, red, white, black and silver, as the Mantas came.
    plain(KIND_SPORTS, Paint::Coats(&[0xf0c419, 0xb3161c, 0xf0eee8, 0x151517, 0xa4a8ab])).marking(0.26).closed(EVERY),
    // Richthofen's red, then a Jasta's yellow, so the two planes are told apart.
    gunned(KIND_PLANE, Paint::Coats(&[0x8f1a14, 0xc99a1e, 0x2f4d7a, 0x3c5a2e]), Slide::gun(0.05, 0.05)).firing(&muzzles::MACHINE_GUN).marking(0.14).propelled(PLANE_PROP),
    plain(KIND_WALKER, Paint::Coats(&[0x7d8a8f, 0x8f8a7d, 0x6e7a73, 0x857c72])).firing(&muzzles::BEAM),
    // The Strv S has no turret: its driver aims the hull and fires, sitting on the left under a round
    // hatch in the roof (the cupola on the right is the absent commander's).
    tank(KIND_STRV, TANK_CAMO, 0.5, Some([-0.6, 0.85, 0.45]), None).marking(0.62).closed(EVERY).tracked(&tracks::CAST_STEEL),
    unlit(KIND_MORTAR, Paint::Modelled).firing(&muzzles::MORTAR),
    // Bare brushed steel, whoever drives it.
    plain(KIND_ROADSTER, Paint::Coats(&[0xb9bdc1])).marking(0.26),
    plain(KIND_DRONE, Paint::Modelled),
    unlit(KIND_HEN, Paint::Modelled),
    unlit(KIND_LOITER, Paint::Modelled).propelled(LOITER_PROP),
    unlit(KIND_PAK, Paint::Modelled).firing(&muzzles::CANNON),
    plain(KIND_TUPP, Paint::Modelled),
    plain(KIND_SNOWMOBILE, Paint::Coats(BODY_COLOURS)),
    plain(KIND_GOLF_CART, Paint::Coats(BODY_COLOURS)).marking(0.18),
    // Painted by its model's own pictures, olive drab and dirty.
    gunned(KIND_TECHNICAL, Paint::Modelled, Slide::gun(0.09, 0.12)).firing(&muzzles::MACHINE_GUN).marking(0.36),
    plain(KIND_SUBMARINE, Paint::Modelled).closed(EVERY).propelled(SUBMARINE_SCREW),
    unlit(KIND_MISSILE, Paint::Modelled),
    // Naval greys and blues, a rescue orange and a mail plane's cream.
    gunned(KIND_SEAPLANE, Paint::Coats(&[0x5f7786, 0xc8672a, 0x2f4d7a, 0xd8cfae]), Slide::gun(0.05, 0.05)).firing(&muzzles::MACHINE_GUN).marking(0.12).propelled(PLANE_PROP),
    // The driver's head shows in the hatch at the front left of the glacis; the gunner's in the flat
    // hatch on the turret's right, behind his sight. The 40 mm barrel kicks back a short way.
    tank(KIND_STRF, TANK_CAMO, 0.18, Some([-0.75, 0.58, -1.6]), Some([0.59, 0.52, 0.38])).firing(&muzzles::AUTOCANNON).marking(0.5).closed(EVERY).tracked(&tracks::PADDED),
    plain(KIND_SNOWRACER, Paint::Coats(BODY_COLOURS)).marking(0.1),
    plain(KIND_TITAN, Paint::Pairs(&[[0xd99a1c, 0x1c3a78], [0xb8402a, 0x2c3138], [0xd8d4c8, 0x2f5d3a], [0x8a9aa8, 0x7a2f2a]])).firing(&muzzles::ROTARY).closed(EVERY),
    plain(KIND_BUS, Paint::Coats(BODY_COLOURS)).marking(0.3).closed(EVERY),
    // The driver's head shows in the hatch in the middle of the front; the gunner's in the hatch on the
    // turret's roof. The 20 mm barrel kicks back a short way.
    tank(KIND_PBV, TANK_CAMO, 0.1, Some([0.0, 0.85, -1.4]), Some([0.0, 0.37, 0.12])).firing(&muzzles::AUTOCANNON).marking(0.38).closed(EVERY).tracked(&tracks::LIGHT_STEEL),
    // Army green, whoever drives it. Its mortars run back along their barrels, at one speed.
    gunned(KIND_AMV, Paint::Coats(&[0x5b6440]), Some(Slide { stroke: 0.25, seconds: 0.35, eased: false, along: true })).firing(&muzzles::MORTAR).marking(0.4).closed(0b101).weathered(),
    // The boat's crew are soldiers, drawn where they are (the driver behind the cockpit's glass, the
    // gunner standing in the ring, the riders on the after deck), so no heads show in hatches. The 25 mm
    // barrel kicks back a short way.
    tank(KIND_CB90, &[[0x6f7a68, 0x939a8e, 0x3e4a3a, 0x4f5a62], [0x5c6756, 0x8a9286, 0x3a4536, 0x3a434a], [0x858c80, 0xa3a99e, 0x4b5648, 0x5c666c]], 0.12, None, None).firing(&muzzles::AUTOCANNON),
    // Rafting colours: red, yellow, blue and grey.
    plain(KIND_RAFT, Paint::Coats(&[0xd8432b, 0xf2b134, 0x2f6fb5, 0x4a5056])).propelled(RAFT_PROP),
    // Its searchlight is the lamp fixed under its nose. The fan's ten blades in the fin turn slower than
    // the main rotor, where a real one's turn nine times as fast: at that speed they would seem to stand
    // still or run backwards at sixty frames a second.
    plain(KIND_AIR_AMBULANCE, Paint::Modelled).closed(EVERY).flying(Rotor { speed: 28.0, tail: 0.55 }, Searchlight::Nose { at: AIR_AMBULANCE_LAMP, ahead: 0.4, dip: 0.25 }),
    // Old white paint, as most of them wear.
    plain(KIND_EPA, Paint::Coats(&[0xe9e6dc])).marking(0.22).closed(EVERY),
    // Cherry red, silver, dark blue, racing green and beige.
    plain(KIND_SAAB_900, Paint::Coats(&[0x8c1c22, 0xb9bcbf, 0x1f2a36, 0x2f4a3a, 0xd9cfae])).closed(EVERY),
    // Midnight blue, silver, burgundy, green and black.
    plain(KIND_SAAB_9000, Paint::Coats(&[0x1b2433, 0x9a9ea3, 0x5e1a1f, 0x3c4a3e, 0x111214])).marking(0.21).closed(EVERY),
    // Navy, beige, dark red, white, olive and grey.
    plain(KIND_VOLVO_240, Paint::Coats(&[0x1e3252, 0xd8ccab, 0x7a1d1d, 0xe8e4d8, 0x4d5a3a, 0x8b8f92])).closed(EVERY),
    // Black, steel blue, silver, wine red and white.
    plain(KIND_VOLVO_740, Paint::Coats(&[0x2b2d30, 0x2a3b5c, 0xa8abad, 0x6b1e23, 0xe2ddd0])).closed(EVERY),
    // Tornado red, black, white, blue and grey.
    plain(KIND_GTI, Paint::Coats(&[0xb2141b, 0x0f0f10, 0xe9e7e1, 0x24365e, 0x7d8285])).closed(EVERY),
    // Beige, red, blue, white and olive.
    plain(KIND_TRANSPORTER, Paint::Coats(&[0xd9cfae, 0x8a2a1d, 0x2f4f7a, 0xe8e4d8, 0x5d6b3a])).marking(0.21).closed(EVERY),
    // White, signal yellow, blue, red and grey.
    plain(KIND_KADETT, Paint::Coats(&[0xf2f0ea, 0xf0c419, 0x2c4f8c, 0xaa1f24, 0x8d9295])).marking(0.19).closed(EVERY),
    // Graphite, dark blue, silver, maroon and white.
    plain(KIND_OMEGA, Paint::Coats(&[0x3a3f45, 0x1d2c4a, 0xa6a9ab, 0x4e1a22, 0xece9e1])).closed(EVERY),
    // Metallic blue, silver, red, white and black.
    plain(KIND_SIERRA, Paint::Coats(&[0x2b4f86, 0x9fa3a6, 0x7c1c20, 0xe6e2d6, 0x1a1b1d])).closed(EVERY),
    // Sand, pale blue, red, white and green.
    plain(KIND_ESCORT, Paint::Coats(&[0xc9b98d, 0x6f8e9e, 0xa7201f, 0xeeebe3, 0x3f5b3a])).marking(0.18).closed(EVERY),
    // Police white, every one of them, under the blue stripe of its model.
    plain(KIND_POLICE_CAR, Paint::Coats(&[0xf1f0ea])).closed(EVERY),
    // Signal yellow below its white top and red stripe.
    plain(KIND_AMBULANCE, Paint::Coats(&[0xf2c81e])).marking(0.21).closed(EVERY),
    plain(KIND_POLICE_VAN, Paint::Coats(&[0xf1f0ea])).marking(0.21).closed(EVERY),
    // The driver's head shows in the hatch at the front right of the hull's roof; the roof gun on the
    // loader's hatch on the turret's left is worked by a soldier, so the gunner's head shows in the
    // commander's hatch on the right. The 120 mm barrel kicks back a good way.
    tank(KIND_STRV122, TANK_CAMO, 0.4, Some([0.5, 0.74, -2.6]), Some([0.6, 0.96, 0.52])).marking(0.62).closed(CREW).tracked(&tracks::PADDED),
    // Gloss black, whoever drives it.
    plain(KIND_SCANNER, Paint::Coats(&[0x0e0f12])).marking(0.25),
    // Its two long blades turn slower than the gunship's five, and its tail rotor about five times as
    // fast as them (1.4 of the main rotor's speed). Its searchlight is fixed under its nose.
    gunned(KIND_POLICE_HELI, Paint::Modelled, Slide::gun(0.04, 0.05)).firing(&muzzles::MACHINE_GUN).closed(DRIVER).flying(Rotor { speed: 22.0, tail: 1.4 }, Searchlight::Nose { at: POLICE_HELI_LAMP, ahead: 0.3, dip: 0.3 }),
    // Greys from pale to slate, and one in dark blue-grey.
    gunned(KIND_ION, Paint::Coats(&[0x8c9198, 0x6a727c, 0xaeb3b9, 0x4b5560]), Slide::gun(0.05, 0.05)).firing(&muzzles::BLASTER).closed(EVERY),
    // The Ion's greys, darker and warmer, and one in olive.
    gunned(KIND_ANVIL, Paint::Coats(&[0x7d8086, 0x5c636b, 0x9a9890, 0x5f6650]), Slide::gun(0.05, 0.05)).firing(&muzzles::BLASTER).closed(DRIVER),
    // Its armour and its trim: gunmetal with red, slate with amber, bone with black and olive with rust.
    // Both its forms wear the same, so a fold changes no colour.
    plain(KIND_SKUA, SKUA_PAINT).firing(&muzzles::AUTOCANNON).closed(EVERY),
    plain(KIND_SKUA_ROBOT, SKUA_PAINT).firing(&muzzles::AUTOCANNON).closed(EVERY),
];

/// Where each kind id's row is in `KINDS`, or `u8::MAX` for an id that is not a vehicle.
static BY_KIND: [u8; 256] = {
    let mut table = [u8::MAX; 256];
    let mut index = 0;
    while index < KINDS.len() {
        table[KINDS[index].kind as usize] = index as u8;
        index += 1;
    }
    table
};

/// How vehicle kind `kind` is drawn, or `None` for an id that is not a vehicle.
pub fn look(kind: u8) -> Option<&'static KindLook> {
    KINDS.get(usize::from(BY_KIND[usize::from(kind)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_vehicle_kind_has_one_look() {
        for def in shared::vehicles::VEHICLES {
            let rows = KINDS.iter().filter(|look| look.kind == def.kind).count();
            assert_eq!(rows, 1, "{} (kind {}) has {rows} rows in KINDS", def.name, def.kind);
        }
        assert_eq!(KINDS.len(), shared::vehicles::VEHICLES.len(), "a row for a kind that is not a vehicle");
        assert_eq!(look(KIND_TANK).map(|look| look.kind), Some(KIND_TANK));
        assert_eq!(look(KIND_SOLDIER), None);
    }

    #[test]
    fn two_cars_of_a_kind_wear_the_coats_their_ids_pick_and_a_titan_its_armour() {
        let paint = look(KIND_VOLVO_240).unwrap().paint;
        assert_ne!(paint.coat(7), paint.coat(8));
        assert_eq!(paint.coat(1), paint.coat(7));
        assert_eq!(look(KIND_TITAN).unwrap().paint.coat(1), Some(0xb8402a));
        assert_eq!(look(KIND_TANK).unwrap().paint.coat(1), None, "camouflage is drawn as modelled where it is not drawn");
        assert_eq!(look(KIND_DRONE).unwrap().paint.coat(1), None);
    }

    #[test]
    fn the_tracked_kinds_and_only_they_have_tracks_drawn() {
        for kind in KINDS {
            let tracked = matches!(kind.kind, KIND_TANK | KIND_STRV | KIND_STRF | KIND_PBV | KIND_STRV122);
            assert_eq!(kind.tracks.is_some(), tracked, "kind {} has tracks drawn where it should not, or the other way round", kind.kind);
            if let Some(tracks) = kind.tracks {
                assert!(tracks.guides == 1 || tracks.guides == 2, "kind {}'s links have {} guide horns", kind.kind, tracks.guides);
            }
        }
    }

    #[test]
    fn the_camouflaged_kinds_and_the_amv_are_weathered_and_the_cars_and_the_gunship_in_its_own_worn_picture_are_not() {
        for kind in KINDS {
            let military = matches!(kind.paint, Paint::Camo(_)) || kind.kind == KIND_AMV;
            assert_eq!(kind.weathering.is_some(), military, "kind {} is weathered where it should not be, or the other way round", kind.kind);
            if let Some(w) = kind.weathering {
                assert!(0.0 <= w.wear[0] && w.wear[0] <= w.wear[1] && w.wear[1] <= 1.0, "kind {}'s wear is {:?}", kind.kind, w.wear);
            }
        }
    }

    #[test]
    fn a_cannon_comes_home_eased_and_a_machine_gun_at_one_speed() {
        let cannon = look(KIND_TANK).unwrap().slide.unwrap();
        assert_eq!(cannon.back(0.0), 0.5);
        assert!((cannon.back(0.175) - 0.125).abs() < 1e-6, "halfway home in time, a quarter of the stroke left");
        assert_eq!(cannon.back(1.0), 0.0);
        let gun = look(KIND_TECHNICAL).unwrap().slide.unwrap();
        assert!((gun.back(0.06) - 0.045).abs() < 1e-6);
        assert_eq!(look(KIND_TITAN).unwrap().slide, None, "a Titan's gun kicks its fist instead");
    }

    #[test]
    fn heads_show_only_in_hatches_and_a_gunner_only_where_there_is_a_turret() {
        assert!(look(KIND_TANK).is_some_and(|look| look.driver_head.is_some() && look.gunner_head.is_some()));
        assert!(look(KIND_STRV).is_some_and(|look| look.driver_head.is_some() && look.gunner_head.is_none()));
        assert!(look(KIND_CB90).is_some_and(|look| look.driver_head.is_none() && look.gunner_head.is_none()));
    }

    #[test]
    fn a_tanks_tracks_mark_wider_than_a_cars_tyres_and_a_snowracers_runners_narrowest() {
        let marks = |kind: u8| look(kind).unwrap().marks;
        assert!(marks(KIND_STRV122) > marks(KIND_TANK) && marks(KIND_TANK) > marks(KIND_JEEP) && marks(KIND_JEEP) > marks(KIND_VOLVO_240));
        assert!(KINDS.iter().all(|look| look.marks >= marks(KIND_SNOWRACER)));
    }

    #[test]
    fn a_tanks_gun_goes_off_as_a_cannon_an_ions_as_a_blaster_and_a_car_has_none() {
        assert_eq!(look(KIND_TANK).unwrap().gun, Some(&muzzles::CANNON));
        assert_eq!(look(KIND_PBV).unwrap().gun, Some(&muzzles::AUTOCANNON));
        assert_eq!(look(KIND_ION).unwrap().gun, Some(&muzzles::BLASTER));
        assert_eq!(look(KIND_VOLVO_240).unwrap().gun, None);
        assert_eq!(look(KIND_HEN).unwrap().gun, None);
    }

    #[test]
    fn every_kind_with_a_rotor_spins_it_and_shines_a_searchlight_and_nothing_else_does() {
        for def in shared::vehicles::VEHICLES {
            let look = look(def.kind).unwrap();
            assert_eq!(look.rotor.is_some(), def.spec.rotor.is_some(), "{}", def.name);
            assert_eq!(look.searchlight.is_some(), def.spec.rotor.is_some(), "{}", def.name);
        }
        assert!(look(KIND_POLICE_HELI).unwrap().rotor.unwrap().speed < look(KIND_HELI).unwrap().rotor.unwrap().speed);
    }

    #[test]
    fn the_planes_their_propellers_and_the_boats_and_the_loiter_their_own_screws_and_nothing_else() {
        let propelled: Vec<u8> = KINDS.iter().filter(|look| look.prop.is_some()).map(|look| look.kind).collect();
        assert_eq!(propelled, [KIND_PLANE, KIND_LOITER, KIND_SUBMARINE, KIND_SEAPLANE, KIND_RAFT]);
        assert_eq!(look(KIND_PLANE).unwrap().prop, look(KIND_SEAPLANE).unwrap().prop);
        assert!(KINDS.iter().all(|look| look.prop.is_none() || look.rotor.is_none()), "a helicopter has rotors, not a propeller");
        assert!(KINDS.iter().filter_map(|look| look.prop).filter(|prop| prop.cut.is_some()).all(|prop| prop == PLANE_PROP), "only a plane has a cut switch");
    }

    #[test]
    fn a_saloons_passengers_are_closed_in_and_a_tanks_roof_gunner_and_a_jeeps_crew_are_not() {
        let saloon = look(KIND_VOLVO_240).unwrap();
        assert!((0..shared::vehicles::vehicle_def(KIND_VOLVO_240).seats as u8).all(|seat| saloon.enclosed(seat)));
        let tank = look(KIND_TANK).unwrap();
        assert!(tank.enclosed(0) && tank.enclosed(1) && !tank.enclosed(2));
        assert!(!look(KIND_JEEP).unwrap().enclosed(0));
        assert!(look(KIND_AMV).unwrap().enclosed(2) && !look(KIND_AMV).unwrap().enclosed(1), "the AMV's roof gunner stands in the open");
    }

    #[test]
    fn guns_munitions_and_the_hen_have_no_lamps() {
        let unlit: Vec<u8> = KINDS.iter().filter(|look| !look.lamps).map(|look| look.kind).collect();
        assert_eq!(unlit, [KIND_MORTAR, KIND_HEN, KIND_LOITER, KIND_PAK, KIND_MISSILE]);
    }
}
