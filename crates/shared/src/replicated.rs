//! The entity state: what each replicated thing is, as components (design.md §2.1).
//!
//! An entity on the wire is the components it has, not a row of its family. Every component is listed
//! once, in the `replicated!` invocation below: its wire id, its fields, and whether it is sent as a
//! difference (`diff`) or whole (`set`). Everything else (the structs, the wire form, diffing,
//! applying, the encoding and the schema the client decodes with) is made from that list, so a new
//! component is one entry there and nothing else on either side.
//!
//! An update is one MessagePack array, `[id, set, (cleared), fields…]`:
//!
//! - `set` is a bit mask of the components whose fields follow, in wire-id order, each component's
//!   fields one after another (no array of their own).
//! - Bit 52 of `set` (`CLEARED`) says a `cleared` mask follows: the components the entity no longer
//!   has, such as a repaired hull's `damage` or a turret shot off.
//! - MessagePack writes a mask in as few bytes as its value needs (1 under bit 7, 3 under bit 16, 5 under
//!   bit 32), so the components that change in most snapshots have the lowest ids: a moving soldier's
//!   or vehicle's update spends one byte on its mask.
//! - A `diff` component is sent as the difference from the receiver's baseline when that baseline
//!   has it, and whole when it does not: its fields widened to `i32` either way. Both sides know which,
//!   since both hold the baseline.
//!
//! An update for an id not in the baseline brings the whole entity: everything it has is set.

use crate::items::HOTBAR_SLOTS;
use crate::protocol::ItemSlot;
use serde::de::{self, SeqAccess, Visitor};
use std::borrow::Borrow;
use serde::ser::SerializeSeq;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Bit 52 of an update's `set` mask: a `cleared` mask follows it. The highest bit a client's JavaScript
/// number holds exactly, so components can have ids up to 51.
pub const CLEARED: u64 = 1 << 52;

/// What every component can do on the wire. Made by `replicated!`; nothing implements it by hand.
pub trait Component: Clone + PartialEq {
    /// Its bit in an update's masks, never reused for another component.
    const ID: u8;
    /// Sent as a difference from the baseline's, rather than whole.
    const DIFF: bool;
    /// Sent only to the receiver who owns the entity (`Replicated::public` leaves it out for anyone
    /// else): the player's own entity, or the vehicle they drive.
    const OWNER: bool;
    /// Its fields in wire order.
    const FIELDS: &'static [Field];
    /// How many numbers each of its fields holds (`Numbers`), in wire order.
    const COUNTS: &'static [usize];
    /// Its fields' numbers, one after another in wire order, written to the start of `out`: how many.
    fn numbers(&self, out: &mut [f64]) -> usize;
    /// How it goes on the wire: itself for a `set` component, its fields as `i32` for a `diff` one.
    type Wire: Clone + PartialEq + std::fmt::Debug;
    /// The whole value, for a receiver whose baseline does not have it.
    fn full(&self) -> Self::Wire;
    /// The change from `base`, for a receiver whose baseline has `base`.
    fn change(&self, base: &Self) -> Self::Wire;
    /// The value `wire` gives, on top of the baseline's `base` (whose presence says which form it is).
    fn rebuild(base: Option<&Self>, wire: &Self::Wire) -> Self;
    fn write<S: SerializeSeq>(wire: &Self::Wire, seq: &mut S) -> Result<(), S::Error>;
    fn read<'de, A: SeqAccess<'de>>(seq: &mut A) -> Result<Self::Wire, A::Error>;
}

/// A component's field: its name, its Rust type, and its unit (`UNITS`), or `""` for a count, a set of
/// bits or an id, which have none.
pub type Field = (&'static str, &'static str, &'static str);

/// A field's value as the plain numbers it holds, in wire order: one for an integer, one per element
/// of an array, and each field of each struct in a list of them. What a client blends and turns into
/// its own units (`UNITS`) without knowing the component.
pub trait Numbers {
    /// How many numbers it holds.
    const COUNT: usize;
    /// Writes them to the start of `out`.
    fn numbers(&self, out: &mut [f64]);
}

macro_rules! numbers {
    ($($t:ty),*) => { $( impl Numbers for $t { const COUNT: usize = 1; fn numbers(&self, out: &mut [f64]) { out[0] = f64::from(*self); } } )* };
}
numbers!(i8, i16, i32, u8, u16, u32);

impl<T: Numbers, const N: usize> Numbers for [T; N] {
    const COUNT: usize = N * T::COUNT;
    fn numbers(&self, out: &mut [f64]) {
        for (k, item) in self.iter().enumerate() {
            item.numbers(&mut out[k * T::COUNT..]);
        }
    }
}

impl Numbers for ItemSlot {
    const COUNT: usize = 3;
    fn numbers(&self, out: &mut [f64]) {
        out[..3].copy_from_slice(&[self.item, self.count, self.ammo].map(f64::from));
    }
}

/// What a field's integer counts, and so how the client turns it into its own units and whether it
/// blends two snapshots' values or takes the nearer one's:
///
/// - `cm`: centimetres (or cm/s), metres on the client; blended.
/// - `mrad`: milliradians, an angle; blended the short way round.
/// - `quat`: part of a unit quaternion scaled by 32767, `w >= 0` left out; blended as a rotation.
/// - `axis`: -127..=127 for -1..=1; blended.
/// - `byte`: 0..=255 for 0..=1, a gauge; the nearer snapshot's.
/// - `dm`: tenths of a metre; the nearer snapshot's.
pub const UNITS: &[&str] = &["cm", "mrad", "quat", "axis", "byte", "dm"];

/// One component as `schema` lists it: its wire id, its field in `Replicated`, its struct, whether it
/// is sent as a difference and only to its owner, and its fields.
#[derive(Clone, Copy, Debug)]
pub struct Schema {
    pub id: u8,
    pub name: &'static str,
    pub ty: &'static str,
    pub diff: bool,
    pub owner: bool,
    pub fields: &'static [Field],
    /// How many numbers each field holds (`Numbers`).
    pub counts: &'static [usize],
}

fn next<'de, T: Deserialize<'de>, A: SeqAccess<'de>>(seq: &mut A) -> Result<T, A::Error> {
    seq.next_element()?.ok_or_else(|| de::Error::custom("an update cut short"))
}

/// Whether a component's entry in `replicated!` is marked `[owner]`.
macro_rules! owner {
    () => {
        false
    };
    (owner) => {
        true
    };
}

macro_rules! count {
    () => { 0 };
    ($head:ident $($rest:ident)*) => { 1 + count!($($rest)*) };
}

/// One component's struct and its `Component` impl.
macro_rules! component {
    (diff $id:literal $owner:tt $(#[$meta:meta])* $Name:ident { $( $(#[$fmeta:meta])* $f:ident : $t:ty $(as $unit:ident)? ),* $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub struct $Name { $( $(#[$fmeta])* pub $f: $t, )* }

        impl Component for $Name {
            const ID: u8 = $id;
            const DIFF: bool = true;
            const OWNER: bool = $owner;
            const FIELDS: &'static [Field] = &[$( (stringify!($f), stringify!($t), stringify!($($unit)?)) ),*];
            const COUNTS: &'static [usize] = &[$( <$t as Numbers>::COUNT ),*];
            fn numbers(&self, out: &mut [f64]) -> usize {
                let mut at = 0;
                $(
                    self.$f.numbers(&mut out[at..]);
                    at += <$t as Numbers>::COUNT;
                )*
                at
            }
            type Wire = [i32; count!($($f)*)];
            fn full(&self) -> Self::Wire {
                [$( self.$f as i32 ),*]
            }
            fn change(&self, base: &Self) -> Self::Wire {
                [$( (self.$f as i32).wrapping_sub(base.$f as i32) ),*]
            }
            fn rebuild(base: Option<&Self>, wire: &Self::Wire) -> Self {
                let mut parts = wire.iter();
                $( let $f = base.map_or(0, |base| base.$f as i32).wrapping_add(*parts.next().expect("one per field")) as $t; )*
                $Name { $( $f ),* }
            }
            fn write<S: SerializeSeq>(wire: &Self::Wire, seq: &mut S) -> Result<(), S::Error> {
                wire.iter().try_for_each(|part| seq.serialize_element(part))
            }
            fn read<'de, A: SeqAccess<'de>>(seq: &mut A) -> Result<Self::Wire, A::Error> {
                let mut wire = [0; count!($($f)*)];
                for part in &mut wire {
                    *part = next(seq)?;
                }
                Ok(wire)
            }
        }

        #[cfg(test)]
        impl $Name {
            fn json(&self) -> String {
                let fields: Vec<String> = vec![$( format!("\"{}\": {}", stringify!($f), json::Json::json(&self.$f)) ),*];
                format!("{{{}}}", fields.join(", "))
            }
        }
    };
    (set $id:literal $owner:tt $(#[$meta:meta])* $Name:ident { $( $(#[$fmeta:meta])* $f:ident : $t:ty $(as $unit:ident)? ),* $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Debug, Default, PartialEq, Eq)]
        pub struct $Name { $( $(#[$fmeta])* pub $f: $t, )* }

        impl Component for $Name {
            const ID: u8 = $id;
            const DIFF: bool = false;
            const OWNER: bool = $owner;
            const FIELDS: &'static [Field] = &[$( (stringify!($f), stringify!($t), stringify!($($unit)?)) ),*];
            const COUNTS: &'static [usize] = &[$( <$t as Numbers>::COUNT ),*];
            fn numbers(&self, out: &mut [f64]) -> usize {
                let mut at = 0;
                $(
                    self.$f.numbers(&mut out[at..]);
                    at += <$t as Numbers>::COUNT;
                )*
                at
            }
            type Wire = Self;
            fn full(&self) -> Self {
                self.clone()
            }
            fn change(&self, _: &Self) -> Self {
                self.clone()
            }
            fn rebuild(_: Option<&Self>, wire: &Self) -> Self {
                wire.clone()
            }
            fn write<S: SerializeSeq>(wire: &Self, seq: &mut S) -> Result<(), S::Error> {
                $( seq.serialize_element(&wire.$f)?; )*
                Ok(())
            }
            fn read<'de, A: SeqAccess<'de>>(seq: &mut A) -> Result<Self, A::Error> {
                Ok($Name { $( $f: next(seq)? ),* })
            }
        }

        #[cfg(test)]
        impl $Name {
            fn json(&self) -> String {
                let fields: Vec<String> = vec![$( format!("\"{}\": {}", stringify!($f), json::Json::json(&self.$f)) ),*];
                format!("{{{}}}", fields.join(", "))
            }
        }
    };
}

/// Every component, and the `Replicated` and `Update` structs that hold them. Listed in wire-id
/// order, which is the order their fields go on the wire.
macro_rules! replicated {
    ($( $mode:ident $id:literal $field:ident $([$owner:ident])? $(#[$meta:meta])* $Name:ident { $($body:tt)* } )*) => {
        $( component!($mode $id { owner!($($owner)?) } $(#[$meta])* $Name { $($body)* }); )*

        /// An entity as it is replicated: the components it has.
        #[derive(Clone, Debug, Default, PartialEq)]
        pub struct Replicated {
            $( pub $field: Option<$Name>, )*
        }

        /// What one snapshot says about one entity: the components set (each in its wire form) and
        /// the ones cleared since the baseline.
        #[derive(Clone, Debug, Default, PartialEq)]
        pub struct Update {
            pub id: u32,
            /// Bits of the components it no longer has.
            pub cleared: u64,
            $( pub $field: Option<<$Name as Component>::Wire>, )*
        }

        /// Bits of the `[owner]` components.
        pub const OWNER_MASK: u64 = 0 $( | if <$Name as Component>::OWNER { 1 << <$Name as Component>::ID } else { 0 } )*;

        impl Replicated {
            /// Bits of the components it has.
            pub fn mask(&self) -> u64 {
                0 $( | if self.$field.is_some() { 1 << <$Name as Component>::ID } else { 0 } )*
            }

            /// Component `id`'s numbers (`Component::numbers`) written to the start of `out`: how
            /// many, or `None` when it does not have that component.
            pub fn numbers(&self, id: u8, out: &mut [f64]) -> Option<usize> {
                match id {
                    $( $id => self.$field.as_ref().map(|component| component.numbers(out)), )*
                    _ => None,
                }
            }

            /// What anyone but its owner is told of it: everything but the `[owner]` components.
            pub fn public(&self) -> Replicated {
                Replicated { $( $field: if <$Name as Component>::OWNER { None } else { self.$field.clone() }, )* }
            }

            /// What entity `id` being `self` says to a receiver whose baseline holds it as `base` (or
            /// not at all). `None` when the baseline holds it and nothing changed.
            pub fn update(&self, id: u32, base: Option<&Replicated>) -> Option<Update> {
                let mut update = Update { id, ..Default::default() };
                $(
                    match (base.and_then(|base| base.$field.as_ref()), self.$field.as_ref()) {
                        (Some(was), Some(now)) if was != now => update.$field = Some(now.change(was)),
                        (None, Some(now)) => update.$field = Some(now.full()),
                        (Some(_), None) => update.cleared |= 1 << <$Name as Component>::ID,
                        _ => {}
                    }
                )*
                (base.is_none() || update.set() != 0).then_some(update)
            }

            /// The entity `update` makes of the baseline's `base` (or of nothing).
            pub fn apply(base: Option<&Replicated>, update: &Update) -> Replicated {
                let mut now = base.cloned().unwrap_or_default();
                $(
                    if update.cleared & (1 << <$Name as Component>::ID) != 0 {
                        now.$field = None;
                    }
                    if let Some(wire) = &update.$field {
                        now.$field = Some(<$Name as Component>::rebuild(base.and_then(|base| base.$field.as_ref()), wire));
                    }
                )*
                now
            }
        }

        impl Update {
            /// Bits of the components it sets, with `CLEARED` when any are cleared.
            pub fn set(&self) -> u64 {
                let set = 0 $( | if self.$field.is_some() { 1 << <$Name as Component>::ID } else { 0 } )*;
                if self.cleared != 0 { set | CLEARED } else { set }
            }
        }

        impl Serialize for Update {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                let set = self.set();
                let len = 2 + usize::from(self.cleared != 0) $( + if self.$field.is_some() { <$Name as Component>::FIELDS.len() } else { 0 } )*;
                let mut seq = serializer.serialize_seq(Some(len))?;
                seq.serialize_element(&self.id)?;
                seq.serialize_element(&set)?;
                if self.cleared != 0 {
                    seq.serialize_element(&self.cleared)?;
                }
                $(
                    if let Some(wire) = &self.$field {
                        <$Name as Component>::write(wire, &mut seq)?;
                    }
                )*
                seq.end()
            }
        }

        impl<'de> Deserialize<'de> for Update {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                struct Fields;
                impl<'de> Visitor<'de> for Fields {
                    type Value = Update;
                    fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                        formatter.write_str("an entity update: [id, set, (cleared), fields…]")
                    }
                    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Update, A::Error> {
                        let id = next(&mut seq)?;
                        let set: u64 = next(&mut seq)?;
                        let cleared = if set & CLEARED != 0 { next(&mut seq)? } else { 0 };
                        let has = |id: u8| set & (1 << id) != 0;
                        Ok(Update {
                            id,
                            cleared,
                            $( $field: if has(<$Name as Component>::ID) { Some(<$Name as Component>::read(&mut seq)?) } else { None }, )*
                        })
                    }
                }
                deserializer.deserialize_seq(Fields)
            }
        }

        #[cfg(test)]
        impl Replicated {
            /// The entity as JSON: each component it has by name, as an object of its fields.
            fn json(&self) -> String {
                let mut parts: Vec<String> = Vec::new();
                $( if let Some(component) = &self.$field { parts.push(format!("\"{}\": {}", stringify!($field), component.json())); } )*
                format!("{{{}}}", parts.join(", "))
            }
        }

        /// Each component as the client decodes it.
        pub fn schema() -> Vec<Schema> {
            vec![$( Schema { id: <$Name as Component>::ID, name: stringify!($field), ty: stringify!($Name), diff: <$Name as Component>::DIFF, owner: <$Name as Component>::OWNER, fields: <$Name as Component>::FIELDS, counts: <$Name as Component>::COUNTS } ),*]
        }
    };
}

replicated! {
    diff 0 place
    /// Where it is, centimetres: a soldier's capsule centre, a vehicle's chassis centre.
    Place { x: i32 as cm, y: i32 as cm, z: i32 as cm }

    diff 1 heading
    /// Its facing, milliradians, 0 facing -Z.
    Heading { yaw: i16 as mrad }

    diff 2 look
    /// How far a soldier on foot, or a rider whose crew show, looks up (+) or down, milliradians; their
    /// `heading` is where they look about, in the world.
    Look { pitch: i16 as mrad }

    diff 3 motion
    /// What a predicted soldier resumes from: vertical speed, and the slide a car's knock left
    /// them in, cm/s.
    Motion { vy: i16 as cm, knock_x: i16 as cm, knock_z: i16 as cm }

    diff 4 orientation
    /// A vehicle's chassis as the x, y, z of a unit quaternion scaled by 32767, `w >= 0`.
    Orientation { qx: i16 as quat, qy: i16 as quat, qz: i16 as quat }

    diff 5 steer
    /// Front wheels as a fraction of full lock, -127..=127, + is right; and how hard the driver works the
    /// engine, -127..=127 (+ ahead, - astern or braking; a helicopter's collective), 0 with nobody driving,
    /// so every client hears it rev, lift off and launch as the driver does; and how its tyres turn
    /// against the ground, -127..=127: up to 127 its driven tyres spinning wholly (a burnout, or floored
    /// against a wall), down to -127 its wheels locked under the brake, so every client sees them spin or
    /// stop, the smoke and the marks, and hears the revs.
    Steer { steer: i8 as axis, throttle: i8 as axis, slip: i8 as axis }

    set 6 flags
    /// `FLAG_*` bits, the `STANCE_*`, and the item in a soldier's hands (`ITEM_*`, 0 for none), so others
    /// can draw it. A vehicle has it only while its lamps (`FLAG_LAMP`) or its siren (`FLAG_SIREN`) are on, or once it is a wreck (`FLAG_WRECKED`).
    Flags { flags: u8, stance: u8, held: u8 }

    set 7 drive [owner]
    /// The exact motion of a vehicle, which its pose does not carry, for its driver's prediction:
    /// velocity, cm/s; angular velocity about the world axes, mrad/s; the front wheels' angle, mrad,
    /// + is right; and the yaw rate a tank has ramped to, mrad/s, + is clockwise.
    Drive { vx: i16 as cm, vy: i16 as cm, vz: i16 as cm, wx: i16 as mrad, wy: i16 as mrad, wz: i16 as mrad, steer: i16 as mrad, spin: i16 as mrad }

    set 8 vitals [owner]
    /// A player's own torso health (0 is dead), how far their reload or bandage has got, 0..=255 of done,
    /// or 0 when neither is going on, and their stamina on foot as their prediction steps it: the points
    /// spent (0 is rested, `STAMINA_FULL` is out) and whether they are winded, 0 or 1.
    /// `parts` is what is left of the head's health and each limb's (`LIMB_*` order), 0 for a limb lost.
    /// `down` is the ticks of knockdown left (`Character::down`) and `strain` how near skis are to catching
    /// an edge (`Character::ski_strain`), for their prediction. `breath` is the air they have left,
    /// 0..=255 of `BREATH_FULL`. `ghost` is the whole seconds a ghost has left as one (SOLDIER.md#ghosts), 0 for
    /// none, and `block` why it may not take shape here and now (`GHOST_BLOCK_*`).
    Vitals { hp: u8, progress: u8 as byte, spent: u16, winded: u8, parts: [u8; 5], down: u8, strain: u8, breath: u8 as byte, ghost: u8, block: u8, wanted: u8 }

    diff 9 velocity
    /// A projectile's velocity, cm/s.
    Velocity { vx: i16 as cm, vy: i16 as cm, vz: i16 as cm }

    set 10 turret
    /// A gun on a mount, as it is drawn: the turret's yaw (+ turns left) and the barrel's elevation (+ is
    /// up), both in the hull's frame; the shots fired, modulo 256, so a client sees a new one as a change;
    /// a field mortar's range dial; how hot a machine gun's barrel is; and `TURRET_*` flags.
    Turret { yaw: i16 as mrad, pitch: i16 as mrad, shots: u8, range: u16 as dm, heat: u8 as byte, flags: u8 }

    set 11 thrust
    /// What is left of a Sentinel's air, a hen's wings' stamina or a drone's battery, or how fast a
    /// helicopter's rotor turns, 0..=255 of full or of its governed speed; and the `THRUST_*` flags: the
    /// nozzles firing, a hen's glide or lift, a drone still linked, a helicopter's rotor turning too slowly.
    Thrust { air: u8 as byte, flags: u8 }

    set 12 titan
    /// A Titan's limbs, as drawn: its left and right fists in its hull frame, its left and right feet
    /// from its hull's centre along the world's axes, and `HANDS_*` flags. The arms and legs between are
    /// the client's to draw. A foot is given where it stands, or the ground it is over while it steps:
    /// `step` is where it is in its walk (`Step::to_byte`), and the client lifts the foot that is in the
    /// air. `weight` is the share of the Titan the
    /// left foot carries. Its pilot's client walks it on from these (`Physics::set_feet`). `head_yaw`
    /// and `head_pitch` are how its head is turned from its hull to follow its pilot's look (+ yaw
    /// turns left, + pitch looks up).
    Titan { lx: i16 as cm, ly: i16 as cm, lz: i16 as cm, rx: i16 as cm, ry: i16 as cm, rz: i16 as cm, flx: i16 as cm, fly: i16 as cm, flz: i16 as cm, frx: i16 as cm, fry: i16 as cm, frz: i16 as cm, flags: u8, step: u8, weight: u8 as byte, head_yaw: i16 as mrad, head_pitch: i16 as mrad }

    set 13 hotbar [owner]
    /// A player's own hotbar.
    Hotbar { slots: [ItemSlot; HOTBAR_SLOTS] }

    set 14 arms
    /// A plane's pilot weapons and engine, as drawn and shown on the crew's gauges: the forward guns'
    /// rounds modulo 256 (the left gun fires the even ones), the heat of both sets of guns (they jam at
    /// 255), the bombs on the rack, and `ARMS_*` flags. A hen sends its clutch of eggs as `bombs`,
    /// and a launcher what is left in its pack.
    Arms { shots: u8, heat: u8 as byte, rear_heat: u8 as byte, bombs: u8, flags: u8 }

    set 15 struck
    /// The last hit a soldier took this life, so everyone sees it flinch: the hits so far, modulo 256 (a
    /// new one is a change), the part struck (`PART_*`, a limb by its `LIMB_*` bit), how much it lost,
    /// the bearing it came from, in the world, and where on the body it struck, from the point the
    /// soldier is drawn from (`Place`, or their head in a seat), all zero when not known (a blast).
    /// Absent until the first hit of a life.
    Struck { count: u8, part: u8, amount: u8, yaw: i16 as mrad, x: i16 as cm, y: i16 as cm, z: i16 as cm }

    set 16 health
    /// A vehicle's health; 0 is a burning wreck.
    Health { hp: u8 }

    set 17 kind
    /// `KIND_*`: which model a soldier, a creature or a vehicle is drawn as.
    Kind { kind: u8 }

    set 18 projectile
    /// `PROJECTILE_*`: what is in flight.
    Projectile { kind: u8 }

    set 19 pickup
    /// `ITEM_*`: what lies on the ground here.
    Pickup { item: u8 }

    set 20 seated
    /// A player sitting in seat `seat` of vehicle `vehicle` (0 drives). They have no `place` of their
    /// own unless their body stays behind (a drone's pilot): they are where the kind's seat puts them.
    /// `step` is how far they are through
    /// getting out by the seat's door, 0 in the seat and 1 standing outside it (VEHICLES.md#doors): getting in
    /// runs it back from 1 to 0.
    Seated { vehicle: u32, seat: u8, step: u8 as byte }

    set 21 fuel
    /// What is left in a vehicle's fuel tank, 0..=255 of full, rounded up: 0 is dry, and its engine
    /// gives nothing (VEHICLES.md#fuel). Only on a kind that burns fuel (`Spec::fuel`).
    Fuel { level: u8 as byte }

    set 22 damage
    /// A hurt hull and wheels, each 0..=255: front, rear, left, right, then the wheels front left, front
    /// right, rear left, rear right (`DAMAGE_*`). A wheel at `WHEEL_GONE` has come off; a tank's slot 4 at
    /// `TURRET_GONE` means its turret has been shot off. Then the parts' states and the fire
    /// (`DAMAGE_PARTS`, `DAMAGE_FIRE`). Absent while unhurt.
    Damage { parts: [u8; 11] }

    set 23 limbs
    /// The limbs a soldier has lost (`LIMB_*`, low four bits) and the stumps that still bleed (the same
    /// bits above `LIMB_BLEED_SHIFT`). Absent while whole.
    Limbs { lost: u8 }

    set 24 carry
    /// What a soldier carries and wears, a mask of `CARRY_*`: the backpack (GAME-MODES.md#the-backpack), skis. Absent when nothing.
    Carry { what: u8 }

    set 25 pintle
    /// A gun on a turret's roof, as drawn and shown on its gunner's gauges: its yaw from the turret and
    /// its elevation, the rounds fired, modulo 256, its heat (it jams at 255) and `PINTLE_*` flags.
    Pintle { yaw: i16 as mrad, pitch: i16 as mrad, shots: u8, heat: u8 as byte, flags: u8 }

    set 26 fell
    /// How a wild animal lying dead was killed (`DEATH_*`), so clients draw it fallen or blown apart.
    /// Present only while it lies there, which it does until it respawns (`FLAG_DEAD`).
    Fell { style: u8 }

    set 27 sub
    /// A submarine's periscope and launch tubes, as drawn and shown on its officer's gauges: a mask of
    /// the tubes loaded (bit `n` for `SUB_TUBE_AT[n]`), the periscope's yaw from the hull (+ turns
    /// left), and `SUB_*` flags (`SUB_MAST_UP`: the periscope is raised).
    Sub { tubes: u8, scope: i16 as mrad, flags: u8 }

    set 28 lifted
    /// A soldier riding chair `chair` of ski lift `lift` (`Manifest::lifts`) in place `seat` (0 on the
    /// left): the client puts them on the chair it draws, which is where their `place` is too (BUILDINGS.md#ski-lifts).
    Lifted { lift: u16, chair: u16, seat: u8 }

    set 29 held
    /// A soldier held in a fist of Titan `vehicle` (hand 0 is its left): they are carried where it is,
    /// which is where their `place` is too, until it lets go.
    Held { vehicle: u32, hand: u8 }

    set 30 doors
    /// A vehicle's doors (`VehicleDef::doors`): how far the left (index 0), the right (index 1) and the
    /// back one (index 2) stand open, as shares of their swing, and bit `n` of `gone` once door `n` has
    /// come off. Left out while every door is shut and on.
    Doors { left: u8 as byte, right: u8 as byte, back: u8 as byte, gone: u8 }

    set 31 reach
    /// An ape's hands (APE.md), as its last tick left them: the left and the right from the middle of
    /// its capsule along the world's axes, and `REACH_*` flags for the ones that are on something.
    /// Others draw its arms to them, and its own client's prediction resumes from them. Only on an ape.
    Reach { lx: i16 as cm, ly: i16 as cm, lz: i16 as cm, rx: i16 as cm, ry: i16 as cm, rz: i16 as cm, flags: u8 }

    set 32 gripped
    /// A soldier in the hands of ape `ape` (APE.md): what its `left` and its `right` hand hold of them
    /// (`PART_HEAD`, `PART_TORSO`, a `LIMB_*`, or `GRIP_NONE` for a hand that holds nothing), and the
    /// hand they hang from (`anchor`, 0 its left). They are carried where that hand is, which is where
    /// their `place` is too, and the other hand pulls at what it holds until it comes off.
    Gripped { ape: u32, left: u8, right: u8, anchor: u8 }

    set 33 side
    /// The side of a battle whose army a vehicle belongs to (`TEAM_BLUE`, `TEAM_RED`), whoever is in it: whose
    /// emblem is painted on it (GAME-MODES.md#the-battle).
    Side { team: u8 }

    diff 34 bend
    /// How the rear car of a vehicle built of two (`Spec::rear`) is turned against its front car, as the x,
    /// y, z of a unit quaternion scaled by 32767, `w >= 0`: it hangs on the joint between them, so this
    /// is all its pose needs. Only on such a vehicle.
    Bend { qx: i16 as quat, qy: i16 as quat, qz: i16 as quat }

    set 35 swing [owner]
    /// How fast that rear car turns about the world's axes, mrad/s, for its driver's prediction, as `drive`
    /// says it of the front one.
    Swing { wx: i16 as mrad, wy: i16 as mrad, wz: i16 as mrad }
}

/// The structs a component field can hold a list of, with their fields in wire order and each one's
/// unit (`UNITS`): they go on the wire as arrays, which the client turns back into objects.
pub const STRUCTS: &[(&str, &[(&str, &str)])] = &[("ItemSlot", &[("item", ""), ("count", ""), ("ammo", "")])];

/// JSON for the client's fixtures.
#[cfg(test)]
mod json {
    pub trait Json {
        fn json(&self) -> String;
    }
    macro_rules! number {
        ($($t:ty),*) => { $( impl Json for $t { fn json(&self) -> String { self.to_string() } } )* };
    }
    number!(i8, i16, i32, u8, u16, u32);
    impl<T: Json> Json for Vec<T> {
        fn json(&self) -> String {
            format!("[{}]", self.iter().map(Json::json).collect::<Vec<_>>().join(", "))
        }
    }
    impl<T: Json, const N: usize> Json for [T; N] {
        fn json(&self) -> String {
            format!("[{}]", self.iter().map(Json::json).collect::<Vec<_>>().join(", "))
        }
    }
    impl Json for crate::protocol::ItemSlot {
        fn json(&self) -> String {
            format!("{{\"item\": {}, \"count\": {}, \"ammo\": {}}}", self.item, self.count, self.ammo)
        }
    }
}

/// What a receiver holds: every entity it has been told of, by id.
pub type Scene = Vec<(u32, Replicated)>;

/// What turns `base` into `now` (both ordered by id): an update for every entity that is new or
/// changed, in id order, and the ids gone. Either may hold its entities shared (`Arc<Replicated>`), as
/// the server's do.
pub fn diff<B: Borrow<Replicated>, N: Borrow<Replicated>>(base: &[(u32, B)], now: &[(u32, N)]) -> (Vec<Update>, Vec<u32>) {
    let mut updates = Vec::new();
    let mut removed = Vec::new();
    let mut held = base.iter().peekable();
    for (id, entity) in now {
        while let Some((gone, _)) = held.next_if(|(was, _)| was < id) {
            removed.push(*gone);
        }
        let was = held.next_if(|(was, _)| was == id).map(|(_, was)| was.borrow());
        updates.extend(entity.borrow().update(*id, was));
    }
    removed.extend(held.map(|(gone, _)| *gone));
    (updates, removed)
}

/// The scene `updates` and `removed` make of `base`. An update for an id that is neither held nor
/// brings the entity whole still adds it, as what it sets.
pub fn apply(base: &[(u32, Replicated)], updates: &[Update], removed: &[u32]) -> Scene {
    let mut scene: Scene = base.iter().filter(|(id, _)| !removed.contains(id)).cloned().collect();
    for update in updates {
        match scene.binary_search_by_key(&update.id, |(id, _)| *id) {
            Ok(at) => scene[at].1 = Replicated::apply(Some(&scene[at].1), update),
            Err(at) => scene.insert(at, (update.id, Replicated::apply(None, update))),
        }
    }
    scene
}

#[cfg(test)]
pub(crate) mod tests;
