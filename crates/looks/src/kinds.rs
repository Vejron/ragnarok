//! What each vehicle kind looks like beyond its model: the paint it wears, how its gun runs back when
//! it fires and how its shot looks at the muzzle, where its crew's heads show in their hatches, and
//! whether it has lamps. Every kind in `shared::vehicles::VEHICLES` has a row in [`KINDS`].

use crate::gear::{Gear, SPITFIRE_GEAR};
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
    /// How its wheels fold away in flight (`looks::gear`), or `None` for a kind whose legs do not fold.
    pub gear: Option<Gear>,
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

    /// As it is, but in one plain coat, picked by its id from `coats`, and drawn clean: for a kind whose detail is
    /// in its baked surface, which wear would hide.
    const fn plainly(self, coats: &'static [u32]) -> Self {
        Self { paint: Paint::Coats(coats), weathering: None, ..self }
    }

    /// As it is, but drawn clean: for a camouflaged kind whose detail is in its baked surface.
    const fn clean(self) -> Self {
        Self { weathering: None, ..self }
    }

    /// As it is, a helicopter whose rotors turn as `rotor` says, with `searchlight`.
    const fn flying(self, rotor: Rotor, searchlight: Searchlight) -> Self {
        Self { rotor: Some(rotor), searchlight: Some(searchlight), ..self }
    }

    /// As it is, its propeller or screw turning as `prop` says.
    const fn propelled(self, prop: Prop) -> Self {
        Self { prop: Some(prop), ..self }
    }

    /// As it is, its wheels folding away in flight as `gear` says.
    const fn folding(self, gear: Gear) -> Self {
        Self { gear: Some(gear), ..self }
    }

    /// Whether seat `seat` of it is closed in.
    pub fn enclosed(&self, seat: u8) -> bool {
        seat < 32 && self.enclosed & (1 << seat) != 0
    }
}

/// The paints of a car whose own kind names none: bright colours handed out by id.
pub const BODY_COLOURS: &[u32] = &[0xff9f1c, 0x2ec4b6, 0xe71d36, 0x5aa9e6, 0xb5e48c, 0xf15bb5, 0xffd23f, 0x9d4edd];

/// The tanks' camouflage, the Swedish M90: a light olive base under khaki, dark green and a violet
/// black, laid on in that order. One fresh, one sun-faded and one dusty.
const TANK_CAMO: &[[u32; 4]] = &[
    [0x7b7b3a, 0x9a9278, 0x4e5034, 0x3b3640],
    [0x82814f, 0xa29b84, 0x575a3e, 0x433f48],
    [0x88855d, 0xa9a189, 0x5e5f46, 0x4a464d],
];

/// The Strv 104's M90, faint: a mid green under a brown with some pink in it, a dark green and a violet grey, all
/// nearly as dark as each other. One fresh, one a little browner and one a little paler.
const FAINT_CAMO: &[[u32; 4]] = &[
    [0x696f56, 0x6f665a, 0x5d634d, 0x5c5659],
    [0x6b6d55, 0x6f6457, 0x5f614d, 0x5d5757],
    [0x70765e, 0x766e63, 0x646b55, 0x635e62],
];

/// How wide the mark of a car's tyre is, metres, unless its row says otherwise.
const CAR_MARKS: f32 = 0.2;

/// A kind with no gun that slides, no hatches, lamps, and a car's tyres.
const fn plain(kind: u8, paint: Paint) -> KindLook {
    KindLook { kind, paint, slide: None, driver_head: None, gunner_head: None, lamps: true, gun: None, marks: CAR_MARKS, rotor: None, prop: None, searchlight: None, enclosed: OPEN, weathering: None, tracks: None, gear: None }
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
    KindLook { kind, paint: Paint::Camo(camo), slide: Slide::cannon(stroke), driver_head, gunner_head, lamps: true, gun: Some(&muzzles::CANNON), marks: CAR_MARKS, rotor: None, prop: None, searchlight: None, enclosed: OPEN, weathering: Some(weathering::IN_SERVICE), tracks: None, gear: None }
}

/// Every vehicle kind, in `VEHICLES`'s order.
pub const KINDS: &[KindLook] = &[
    // The Bronco's two-tones: tan, red, blue, brown and white over the tub.
    plain(KIND_JEEP, Paint::Coats(&[0xc79a5b, 0x9b2a22, 0x2d4a78, 0x5a3b26, 0xe8e2d2])).marking(0.32),
    // The driver's head shows in the hatch at the front left of the hull's roof; the gunner's in the
    // loader's hatch on the turret's left.
    tank(KIND_TANK, FAINT_CAMO, 0.5, Some([-0.49, 0.74, -2.16]), Some([-0.37, 0.64, 0.48])).marking(0.6).closed(CREW).tracked(&tracks::CAST_STEEL).clean(),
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
    // The army's plain green, as its rims are in the model. The gunner is out in the open air.
    gunned(KIND_RG32, Paint::Coats(&[0x55654f]), Slide::gun(0.05, 0.08)).firing(&muzzles::MACHINE_GUN).marking(0.34).closed(0b1011),
    plain(KIND_SUBMARINE, Paint::Modelled).closed(EVERY).propelled(SUBMARINE_SCREW),
    unlit(KIND_MISSILE, Paint::Modelled),
    // Naval greys and blues, a rescue orange and a mail plane's cream.
    gunned(KIND_SEAPLANE, Paint::Coats(&[0x5f7786, 0xc8672a, 0x2f4d7a, 0xd8cfae]), Slide::gun(0.05, 0.05)).firing(&muzzles::MACHINE_GUN).marking(0.12).propelled(PLANE_PROP),
    // The driver's head shows in the hatch at the front left of the glacis; the gunner's in the flat
    // hatch on the turret's right, behind his sight. The 40 mm barrel kicks back a short way. In the army's plain
    // grey-green, with no camouflage over it.
    tank(KIND_STRF, TANK_CAMO, 0.18, Some([-0.75, 0.58, -1.6]), Some([0.59, 0.52, 0.38])).firing(&muzzles::AUTOCANNON).marking(0.5).closed(EVERY).tracked(&tracks::PADDED).plainly(&[0x86887a]),
    plain(KIND_SNOWRACER, Paint::Coats(BODY_COLOURS)).marking(0.1),
    plain(KIND_TITAN, Paint::Pairs(&[[0xd99a1c, 0x1c3a78], [0xb8402a, 0x2c3138], [0xd8d4c8, 0x2f5d3a], [0x8a9aa8, 0x7a2f2a]])).firing(&muzzles::ROTARY).closed(EVERY),
    plain(KIND_BUS, Paint::Coats(BODY_COLOURS)).marking(0.3).closed(EVERY),
    // The driver's head shows in the hatch in the middle of the front; the gunner's in the hatch on the
    // turret's left. The 20 mm barrel kicks back a short way. In the army's plain dark grey-green, with no camouflage
    // over it.
    tank(KIND_PBV, TANK_CAMO, 0.1, Some([0.0, 0.85, -1.24]), Some([-0.25, 0.37, 0.12])).firing(&muzzles::AUTOCANNON).marking(0.38).closed(EVERY).tracked(&tracks::LIGHT_STEEL).plainly(&[0x546156]),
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
    // Painted by its model's picture, worn grey armour with red trim, on the jet and on the robot it
    // folds into alike.
    plain(KIND_SKUA, Paint::Modelled).firing(&muzzles::AUTOCANNON).closed(EVERY),
    plain(KIND_SKUA_ROBOT, Paint::Modelled).firing(&muzzles::AUTOCANNON).closed(EVERY),
    // Painted by its model's own picture, brown and green; its guns run back inside its wings.
    gunned(KIND_SPITFIRE, Paint::Modelled, Slide::gun(0.04, 0.05)).marking(0.16).closed(EVERY).propelled(PLANE_PROP).folding(SPITFIRE_GEAR),
    // The AMV's army green, under the red crosses of its model.
    plain(KIND_BV206, Paint::Coats(&[0x66755f])).marking(0.6).closed(EVERY).tracked(&tracks::RUBBER_BAND),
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
    fn a_cannon_comes_home_eased_and_a_machine_gun_at_one_speed() {
        let cannon = look(KIND_TANK).unwrap().slide.unwrap();
        assert_eq!(cannon.back(0.0), 0.5);
        assert!((cannon.back(0.175) - 0.125).abs() < 1e-6, "halfway home in time, a quarter of the stroke left");
        assert_eq!(cannon.back(1.0), 0.0);
        let gun = look(KIND_RG32).unwrap().slide.unwrap();
        assert!((gun.back(0.04) - 0.025).abs() < 1e-6);
        assert_eq!(look(KIND_TITAN).unwrap().slide, None, "a Titan's gun kicks its fist instead");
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
}
