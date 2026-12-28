//! Items a player can carry in the hotbar. Mirrored in `client/src/sim/items.ts`.

use crate::armor::Pen;
use crate::consts::TICK_RATE;
use crate::protocol::{KIND_DRONE, KIND_LOITER, WEAPON_DISC, WEAPON_DRONE, WEAPON_GOLF, WEAPON_FLARE, WEAPON_GRENADE, WEAPON_K98, WEAPON_LAUNCHER, WEAPON_LOITER, WEAPON_REVOLVER, WEAPON_RIFLE, WEAPON_SHOTGUN, WEAPON_SNIPER};

/// Slots in the hotbar. A player picks one with the `slot` field of their input.
pub const HOTBAR_SLOTS: usize = 5;

/// `ItemSlot::0` on the wire and in ground pickups. Zero is an empty slot.
pub const ITEM_NONE: u8 = 0;
pub const ITEM_REVOLVER: u8 = 1;
pub const ITEM_AK5: u8 = 2;
pub const ITEM_GRENADE: u8 = 3;
pub const ITEM_BANDAGE: u8 = 4;
pub const ITEM_SNIPER: u8 = 5;
/// Dropped by a rooster, never scattered. Heals to full.
pub const ITEM_GOLDEN_EGG: u8 = 6;
pub const ITEM_SHOTGUN: u8 = 7;
/// An FPV drone: launched from the hand and flown in its owner's place until it blows up.
pub const ITEM_DRONE: u8 = 8;
/// A loitering drone: launched high above and behind its owner, and flown into a target.
pub const ITEM_LOITER: u8 = 9;
/// A flare gun: one shot sends a flare up that hangs under a parachute, lighting the ground below.
pub const ITEM_FLARE: u8 = 10;
/// Bricks: fire puts a cube where the crosshair is, aim and fire digs one out (`crate::construct`).
/// Never used up.
pub const ITEM_BRICKS: u8 = 11;
/// A Carl Gustaf recoilless rifle, over the shoulder: each shot is a rocket (`PROJECTILE_ROCKET`), and
/// it goes when the last of its `stack` is fired. Aim held looks down its sight.
pub const ITEM_CARL_GUSTAF: u8 = 12;
/// An anti-tank rifle: one hard-cored round at a time, which goes through a tank's sides, turret sides
/// and rear (not its front), a Strv S's sides and casemate, or a Pak's shield (`crate::armor`).
pub const ITEM_AT_RIFLE: u8 = 13;
/// Golf clubs: hold fire to charge a swing, let go to hit the ball at your feet (`crate::consts::GOLF_*`).
/// The driver sends it far, and higher with aim held; the putter rolls it along the green.
pub const ITEM_DRIVER: u8 = 14;
pub const ITEM_PUTTER: u8 = 15;
/// Disc golf discs: thrown on the golf swing's meter (`crate::disc_golf`), and never used up: the disc
/// lies where it lands, and its thrower's next throw is made from there. The driver flies far, turning
/// and fading; the putter flies short and straight, for the basket.
pub const ITEM_DISC_DRIVER: u8 = 16;
pub const ITEM_DISC_PUTTER: u8 = 17;
/// A Mauser K98, a bolt-action rifle with plain sights: a round a second, twelve to its magazine.
pub const ITEM_K98: u8 = 18;
/// One past the largest item id.
pub const ITEM_COUNT: u8 = 19;
/// The input's `slot` with nothing in hand: the gun is slung, the hands are free.
pub const SLOT_NONE: u8 = 255;

/// What a soldier carries, a slot each, unless their player chose otherwise (`can_start_with`).
pub const STANDARD_LOADOUT: [u8; HOTBAR_SLOTS] = [ITEM_AK5, ITEM_SNIPER, ITEM_FLARE, ITEM_DRONE, ITEM_BRICKS];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    /// A hitscan weapon fired from the eye.
    Gun,
    /// Thrown, and bursts after a fuse.
    Grenade,
    /// Used over time to restore health.
    Heal,
    /// Launched, then flown by its owner as a drone vehicle of this kind (see the `Drones` mechanic).
    Drone(u8),
    /// Fires a flare: light, not harm.
    Flare,
    /// Places and digs out cubes (`crate::construct`).
    Build,
    /// Fires a rocket from the eye towards the crosshair, or along the look down its sight.
    Launcher,
    /// A golf club: held fire charges a swing, letting go hits the ball in reach (`club`).
    Club,
    /// A disc golf disc: held fire charges a throw on the golf meter, and the strike throws it (`disc`).
    Disc,
}

/// How a golf club sends the ball: at most `speed` m/s on a full swing, `loft` radians above level,
/// or `high_loft` with aim held.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Club {
    pub speed: f32,
    pub loft: f32,
    pub high_loft: f32,
}

/// The club `item` is, if it is one.
pub fn club(item: u8) -> Option<Club> {
    use crate::consts::*;
    match item {
        ITEM_DRIVER => Some(Club { speed: GOLF_DRIVER_SPEED, loft: GOLF_DRIVER_LOFT, high_loft: GOLF_DRIVER_HIGH_LOFT }),
        ITEM_PUTTER => Some(Club { speed: GOLF_PUTTER_SPEED, loft: 0.0, high_loft: 0.0 }),
        _ => None,
    }
}

/// How a disc golf disc flies (`crate::disc_golf::step`). It leaves the hand at most at `speed` m/s on
/// a full throw, `loft` radians above the look, or `high_loft` with aim held. Its wing carries all its
/// weight at `float` m/s along the ground (and a share of it by the square of its speed below that);
/// `drag` is the speed it loses each second for each (m/s)² it flies at. Thrown hard it turns to the
/// right, `turn` rad/s at its full speed, and as it slows it fades to the left, `fade` rad/s when it
/// has all but stopped.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Disc {
    pub speed: f32,
    pub loft: f32,
    pub high_loft: f32,
    pub float: f32,
    pub drag: f32,
    pub turn: f32,
    pub fade: f32,
}

/// The disc `item` is, if it is one.
pub fn disc(item: u8) -> Option<Disc> {
    use crate::consts::*;
    match item {
        ITEM_DISC_DRIVER => Some(Disc {
            speed: DISC_DRIVER_SPEED,
            loft: DISC_LOFT,
            high_loft: DISC_DRIVER_HIGH_LOFT,
            float: DISC_DRIVER_FLOAT,
            drag: DISC_DRIVER_DRAG,
            turn: DISC_DRIVER_TURN,
            fade: DISC_DRIVER_FADE,
        }),
        ITEM_DISC_PUTTER => Some(Disc {
            speed: DISC_PUTTER_SPEED,
            loft: DISC_LOFT,
            high_loft: DISC_PUTTER_HIGH_LOFT,
            float: DISC_PUTTER_FLOAT,
            drag: DISC_PUTTER_DRAG,
            turn: 0.0,
            fade: DISC_PUTTER_FADE,
        }),
        _ => None,
    }
}

/// The projectile a thrown disc `item` flies as.
pub fn disc_projectile(item: u8) -> u8 {
    if item == ITEM_DISC_PUTTER { crate::protocol::PROJECTILE_DISC_PUTTER } else { crate::protocol::PROJECTILE_DISC_DRIVER }
}

/// The disc a projectile of `kind` is, or `ITEM_NONE`.
pub fn disc_of_projectile(kind: u8) -> u8 {
    match kind {
        crate::protocol::PROJECTILE_DISC_DRIVER => ITEM_DISC_DRIVER,
        crate::protocol::PROJECTILE_DISC_PUTTER => ITEM_DISC_PUTTER,
        _ => ITEM_NONE,
    }
}

/// How a hitscan round loses damage with distance: all of it up to `start` metres, then a straight
/// line down to `min` (a fraction) at `end`, and `min` beyond.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Falloff {
    pub start: f32,
    pub end: f32,
    pub min: f32,
}

impl Falloff {
    /// Full damage at any distance.
    pub const NONE: Falloff = Falloff { start: 0.0, end: 0.0, min: 1.0 };

    /// The fraction of its damage a round keeps after `dist` metres.
    pub fn scale(&self, dist: f32) -> f32 {
        if dist <= self.start {
            return 1.0;
        }
        let along = if self.end > self.start { ((dist - self.start) / (self.end - self.start)).min(1.0) } else { 1.0 };
        1.0 - (1.0 - self.min) * along
    }

    /// `damage` after `dist` metres: never less than 1, or a far hit would do nothing at all.
    pub fn apply(&self, damage: u8, dist: f32) -> u8 {
        if damage == 0 {
            return 0;
        }
        ((f32::from(damage) * self.scale(dist)).round() as u8).max(1)
    }
}

/// How a gun climbs in its shooter's hands: each shot lifts their aim `rise` radians and turns it
/// `left` radians to the left, give or take `jitter` radians either way. The client moves its own aim
/// by it, so the next round goes where the gun was pushed; down a scope most of it only throws the
/// view and settles back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recoil {
    pub rise: f32,
    pub left: f32,
    pub jitter: f32,
}

impl Recoil {
    pub const NONE: Recoil = Recoil { rise: 0.0, left: 0.0, jitter: 0.0 };
}

/// How long a magazine change takes, ticks: the AK5's, the sniper's, the K98's and the AT rifle's. The length of the
/// soldier's `reload` clip, which plays over it (PEOPLE.md#gun-handling; `character.spec.ts` keeps them equal).
pub const RELOAD_MAG_TICKS: u32 = 2 * TICK_RATE;
/// How long the shotgun takes to reload, ticks: four shells into the tube and the pump worked, as long
/// as the `reload_shell` clip.
pub const RELOAD_SHELL_TICKS: u32 = 12 * TICK_RATE / 5;
/// How long the revolver takes to reload, ticks: as long as the `pistol_reload` clip.
pub const RELOAD_REVOLVER_TICKS: u32 = 8 * TICK_RATE / 5;

#[derive(Clone, Copy, Debug)]
pub struct ItemDef {
    pub name: &'static str,
    pub kind: ItemKind,
    /// Held fire keeps shooting (a gun) rather than needing a fresh press.
    pub auto: bool,
    /// Hitscan damage, or health restored by a heal.
    pub damage: u8,
    /// Ticks between uses.
    pub cooldown_ticks: u32,
    /// Rounds in a full magazine; zero for items that do not reload.
    pub mag: u8,
    pub reload_ticks: u32,
    pub range: f32,
    /// Half-angle of the cone a bot's shot is scattered over, and a shotgun's further pellets, radians.
    /// A player's shot goes true, from the gun towards the crosshair.
    pub spread: f32,
    /// How each shot climbs the shooter's aim.
    pub recoil: Recoil,
    /// Fires a round that flies (`PROJECTILE_BULLET`: speed `BULLET_SPEED`, a little drop) and hits when it arrives, instead of a hitscan.
    pub projectile: bool,
    /// Hitscan rays one trigger pull fires, each doing `damage`, each scattered on its own.
    pub pellets: u8,
    /// How `damage` falls off with the distance a ray travelled before it hit.
    pub falloff: Falloff,
    /// How much armour its round goes through (`crate::armor`): a rifle's none of a tank's.
    pub pen: Pen,
    /// Walking speed multiplier while aim is held (`BUTTON_ALT`) with this gun in hand.
    pub aim_speed: f32,
    /// Can be scoped (aim held): the shot then leaves the eye along the look direction.
    pub scope: bool,
    /// Most that fit in one slot.
    pub stack: u8,
    /// How the soldier holding it stands and aims (both clients' gait).
    pub stance: Stance,
    /// Which gun's report its shots are heard with, for an item that fires.
    pub sound: GunSound,
    /// How it is named in shot and kill events.
    pub weapon: u8,
}

/// How a soldier holds an item: a long gun at the shoulder, a pistol in both hands, something carried
/// in one hand, or a launcher over the shoulder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stance {
    Rifle,
    Pistol,
    Hold,
    Shoulder,
}

/// The report a gun's shots are heard with (the browser's `gun_<name>` sounds).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GunSound {
    Rifle,
    Revolver,
    Sniper,
    Shotgun,
}

const REVOLVER: ItemDef = ItemDef {
    name: "Revolver",
    kind: ItemKind::Gun,
    auto: false,
    damage: 35,
    cooldown_ticks: 30,
    mag: 6,
    // As long as the revolver's reload clip: the cylinder out, rounds in and shut (PEOPLE.md#gun-handling).
    reload_ticks: RELOAD_REVOLVER_TICKS,
    range: 150.0,
    // A little wild from the hip; aiming tightens it.
    spread: 0.015,
    // A heavy kick up and a little to the left: the next shot wants pulling back down.
    recoil: Recoil { rise: 0.014, left: 0.003, jitter: 0.002 },
    projectile: true,
    pellets: 1,
    falloff: Falloff { start: 30.0, end: 150.0, min: 0.6 },
    pen: Pen::ball(4.0, 2.0, 150.0, 9.0),
    aim_speed: 0.8,
    scope: false,
    stack: 1,
    stance: Stance::Pistol,
    sound: GunSound::Revolver,
    weapon: WEAPON_REVOLVER,
};

const AK5: ItemDef = ItemDef {
    name: "AK5",
    kind: ItemKind::Gun,
    auto: true,
    damage: 12,
    cooldown_ticks: 6,
    mag: 30,
    // As long as the magazine change clip (PEOPLE.md#gun-handling).
    reload_ticks: RELOAD_MAG_TICKS,
    range: 200.0,
    spread: 0.02,
    // A burst walks up and drifts left unless held down.
    recoil: Recoil { rise: 0.004, left: 0.0012, jitter: 0.0008 },
    projectile: true,
    pellets: 1,
    falloff: Falloff { start: 25.0, end: 200.0, min: 0.5 },
    pen: Pen::ball(8.0, 5.0, 300.0, 5.56),
    aim_speed: 0.6,
    // Its scope is a low one, of twice (`looks::sights`).
    scope: true,
    stack: 1,
    stance: Stance::Rifle,
    sound: GunSound::Rifle,
    weapon: WEAPON_RIFLE,
};

const SNIPER: ItemDef = ItemDef {
    name: "Sniper",
    kind: ItemKind::Gun,
    auto: false,
    damage: 90,
    cooldown_ticks: 2 * TICK_RATE,
    mag: 5,
    // As long as the magazine change clip (PEOPLE.md#gun-handling).
    reload_ticks: RELOAD_MAG_TICKS,
    range: 400.0,
    // Wild from the hip; scoping removes it.
    spread: 0.05,
    recoil: Recoil { rise: 0.035, left: 0.0, jitter: 0.008 },
    projectile: true,
    pellets: 1,
    falloff: Falloff::NONE,
    // Hard-cored: it goes on through what it gets into, rather than stopping in the first thing.
    pen: Pen::ap(12.0, 9.0, 400.0, 7.62),
    aim_speed: 0.4,
    scope: true,
    stack: 1,
    stance: Stance::Rifle,
    sound: GunSound::Sniper,
    weapon: WEAPON_SNIPER,
};

const K98: ItemDef = ItemDef {
    name: "K98",
    kind: ItemKind::Gun,
    auto: false,
    damage: 40,
    // The bolt worked by a quick hand.
    cooldown_ticks: TICK_RATE,
    mag: 12,
    // As long as the magazine change clip (PEOPLE.md#gun-handling).
    reload_ticks: RELOAD_MAG_TICKS,
    range: 400.0,
    spread: 0.02,
    // A full-power cartridge: it kicks harder than the revolver, less than the sniper's.
    recoil: Recoil { rise: 0.022, left: 0.002, jitter: 0.004 },
    projectile: true,
    pellets: 1,
    // A long barrel: it hits as hard at 200 m as at the muzzle.
    falloff: Falloff { start: 200.0, end: 400.0, min: 0.8 },
    pen: Pen::ball(9.0, 6.0, 400.0, 7.92),
    aim_speed: 0.55,
    scope: false,
    stack: 1,
    stance: Stance::Rifle,
    sound: GunSound::Sniper,
    weapon: WEAPON_K98,
};

const SHOTGUN: ItemDef = ItemDef {
    name: "Shotgun",
    kind: ItemKind::Gun,
    auto: false,
    // Per pellet: ten of them at point blank are more than a full health bar.
    damage: 12,
    cooldown_ticks: TICK_RATE,
    mag: 5,
    // As long as the shotgun's reload clip: four shells into the tube and the pump (PEOPLE.md#gun-handling).
    reload_ticks: RELOAD_SHELL_TICKS,
    range: 40.0,
    // A wide cone from the hip; aiming tightens it.
    spread: 0.06,
    recoil: Recoil::NONE,
    projectile: false,
    pellets: 10,
    falloff: Falloff { start: 8.0, end: 40.0, min: 0.25 },
    pen: Pen::ball(1.0, 0.5, 40.0, 8.0),
    aim_speed: 0.7,
    scope: false,
    stack: 1,
    stance: Stance::Rifle,
    sound: GunSound::Shotgun,
    weapon: WEAPON_SHOTGUN,
};

const GRENADE: ItemDef = ItemDef {
    name: "Grenade",
    kind: ItemKind::Grenade,
    auto: false,
    damage: 0,
    cooldown_ticks: TICK_RATE,
    mag: 0,
    reload_ticks: 0,
    range: 0.0,
    spread: 0.0,
    recoil: Recoil::NONE,
    projectile: false,
    pellets: 1,
    falloff: Falloff::NONE,
    pen: Pen::NONE,
    aim_speed: 1.0,
    scope: false,
    stack: 3,
    stance: Stance::Hold,
    sound: GunSound::Rifle,
    weapon: WEAPON_GRENADE,
};

const BANDAGE: ItemDef = ItemDef {
    name: "Bandage",
    kind: ItemKind::Heal,
    auto: false,
    damage: 40,
    cooldown_ticks: 0,
    mag: 0,
    reload_ticks: 0,
    range: 0.0,
    spread: 0.0,
    recoil: Recoil::NONE,
    projectile: false,
    pellets: 1,
    falloff: Falloff::NONE,
    pen: Pen::NONE,
    aim_speed: 1.0,
    scope: false,
    stack: 5,
    stance: Stance::Hold,
    sound: GunSound::Rifle,
    weapon: WEAPON_RIFLE,
};

const GOLDEN_EGG: ItemDef = ItemDef {
    name: "Golden egg",
    kind: ItemKind::Heal,
    auto: false,
    // Saturates at `PLAYER_MAX_HP`: a full heal.
    damage: u8::MAX,
    cooldown_ticks: 0,
    mag: 0,
    reload_ticks: 0,
    range: 0.0,
    spread: 0.0,
    recoil: Recoil::NONE,
    projectile: false,
    pellets: 1,
    falloff: Falloff::NONE,
    pen: Pen::NONE,
    aim_speed: 1.0,
    scope: false,
    stack: 1,
    stance: Stance::Hold,
    sound: GunSound::Rifle,
    weapon: WEAPON_RIFLE,
};

const DRONE: ItemDef = ItemDef {
    name: "FPV drone",
    kind: ItemKind::Drone(KIND_DRONE),
    auto: false,
    // The blast's is `DRONE_DAMAGE`.
    damage: 0,
    cooldown_ticks: TICK_RATE,
    mag: 0,
    reload_ticks: 0,
    range: 0.0,
    spread: 0.0,
    recoil: Recoil::NONE,
    projectile: false,
    pellets: 1,
    falloff: Falloff::NONE,
    pen: Pen::NONE,
    aim_speed: 1.0,
    scope: false,
    stack: 1,
    stance: Stance::Hold,
    sound: GunSound::Rifle,
    weapon: WEAPON_DRONE,
};

const LOITER: ItemDef = ItemDef {
    name: "Loitering drone",
    kind: ItemKind::Drone(KIND_LOITER),
    auto: false,
    // The blast's is its vehicle's `DroneDef::damage`.
    damage: 0,
    cooldown_ticks: TICK_RATE,
    mag: 0,
    reload_ticks: 0,
    range: 0.0,
    spread: 0.0,
    recoil: Recoil::NONE,
    projectile: false,
    pellets: 1,
    falloff: Falloff::NONE,
    pen: Pen::NONE,
    aim_speed: 1.0,
    scope: false,
    stack: 1,
    stance: Stance::Hold,
    sound: GunSound::Rifle,
    weapon: WEAPON_LOITER,
};

const FLARE: ItemDef = ItemDef {
    name: "Flare gun",
    kind: ItemKind::Flare,
    auto: false,
    damage: 0,
    cooldown_ticks: TICK_RATE,
    mag: 0,
    reload_ticks: 0,
    range: 0.0,
    spread: 0.0,
    recoil: Recoil::NONE,
    projectile: false,
    pellets: 1,
    falloff: Falloff::NONE,
    pen: Pen::NONE,
    aim_speed: 1.0,
    scope: false,
    // Flares left; the gun goes when the last is fired.
    stack: 3,
    stance: Stance::Pistol,
    sound: GunSound::Revolver,
    weapon: WEAPON_FLARE,
};

const BRICKS: ItemDef = ItemDef {
    name: "Bricks",
    kind: ItemKind::Build,
    // Held fire keeps building, a cube every `BUILD_COOLDOWN_TICKS`.
    auto: true,
    damage: 0,
    cooldown_ticks: crate::consts::BUILD_COOLDOWN_TICKS,
    mag: 0,
    reload_ticks: 0,
    range: crate::consts::BUILD_REACH,
    spread: 0.0,
    recoil: Recoil::NONE,
    projectile: false,
    pellets: 1,
    falloff: Falloff::NONE,
    pen: Pen::NONE,
    aim_speed: 1.0,
    scope: false,
    stack: 1,
    stance: Stance::Hold,
    sound: GunSound::Rifle,
    weapon: WEAPON_RIFLE,
};

const CARL_GUSTAF: ItemDef = ItemDef {
    name: "Carl Gustaf",
    kind: ItemKind::Launcher,
    auto: false,
    // Its rocket's blast, in place of a helicopter rocket's `ROCKET_DAMAGE`.
    damage: 160,
    // Loading the next round.
    cooldown_ticks: 5 * TICK_RATE / 2,
    mag: 0,
    reload_ticks: 0,
    // How far out the crosshair is looked for: the rocket itself flies until `ROCKET_TTL_TICKS` run out.
    range: 400.0,
    // Off the shoulder from the hip it wanders; down the sight it goes true.
    spread: 0.03,
    recoil: Recoil::NONE,
    projectile: false,
    pellets: 1,
    falloff: Falloff::NONE,
    // Its shaped charge: through a tank's front with a little to spare, and a Titan's chest only just.
    pen: Pen::he(100.0, 84.0),
    aim_speed: 0.4,
    scope: true,
    // Rounds left; the tube goes when the last is fired.
    stack: 3,
    stance: Stance::Shoulder,
    sound: GunSound::Sniper,
    weapon: WEAPON_LAUNCHER,
};

const AT_RIFLE: ItemDef = ItemDef {
    name: "AT rifle",
    kind: ItemKind::Gun,
    auto: false,
    damage: 100,
    cooldown_ticks: 3 * TICK_RATE / 2,
    // A round at a time, loaded by hand.
    mag: 1,
    // As long as the magazine change clip (PEOPLE.md#gun-handling).
    reload_ticks: RELOAD_MAG_TICKS,
    range: 400.0,
    // Long and heavy: wild from the hip, true once braced (aim held).
    spread: 0.06,
    recoil: Recoil::NONE,
    projectile: true,
    pellets: 1,
    falloff: Falloff::NONE,
    // Through a tank's 30 mm sides and turret at fighting ranges, never its front.
    pen: Pen::ap(40.0, 30.0, 300.0, 7.92),
    aim_speed: 0.35,
    scope: false,
    stack: 1,
    // Shown and credited as a sniper's shot: a heavy round that lands where it was aimed.
    stance: Stance::Rifle,
    sound: GunSound::Sniper,
    weapon: WEAPON_SNIPER,
};

const fn golf_club(name: &'static str) -> ItemDef {
    ItemDef {
        name,
        kind: ItemKind::Club,
        auto: false,
        damage: 0,
        cooldown_ticks: TICK_RATE / 2,
        mag: 0,
        reload_ticks: 0,
        range: crate::consts::GOLF_REACH,
        spread: 0.0,
        recoil: Recoil::NONE,
        projectile: false,
        pellets: 1,
        falloff: Falloff::NONE,
        pen: Pen::NONE,
        aim_speed: 1.0,
        scope: false,
        stack: 1,
        stance: Stance::Hold,
        sound: GunSound::Rifle,
        weapon: WEAPON_GOLF,
    }
}

const DRIVER: ItemDef = golf_club("Driver");
const PUTTER: ItemDef = golf_club("Putter");

const fn disc_item(name: &'static str) -> ItemDef {
    ItemDef { range: crate::consts::DISC_REACH, kind: ItemKind::Disc, weapon: WEAPON_DISC, ..golf_club(name) }
}

const DISC_DRIVER: ItemDef = disc_item("Driver disc");
const DISC_PUTTER: ItemDef = disc_item("Putter disc");

/// Whether a player may choose to start with `item`: anything but what only a rooster gives.
pub fn can_start_with(item: u8) -> bool {
    item != ITEM_GOLDEN_EGG && def(item).is_some()
}

/// The definition of `item`; `None` for an empty slot or an unknown id.
pub fn def(item: u8) -> Option<&'static ItemDef> {
    match item {
        ITEM_REVOLVER => Some(&REVOLVER),
        ITEM_AK5 => Some(&AK5),
        ITEM_GRENADE => Some(&GRENADE),
        ITEM_BANDAGE => Some(&BANDAGE),
        ITEM_SNIPER => Some(&SNIPER),
        ITEM_SHOTGUN => Some(&SHOTGUN),
        ITEM_GOLDEN_EGG => Some(&GOLDEN_EGG),
        ITEM_DRONE => Some(&DRONE),
        ITEM_LOITER => Some(&LOITER),
        ITEM_FLARE => Some(&FLARE),
        ITEM_BRICKS => Some(&BRICKS),
        ITEM_CARL_GUSTAF => Some(&CARL_GUSTAF),
        ITEM_AT_RIFLE => Some(&AT_RIFLE),
        ITEM_DRIVER => Some(&DRIVER),
        ITEM_PUTTER => Some(&PUTTER),
        ITEM_DISC_DRIVER => Some(&DISC_DRIVER),
        ITEM_DISC_PUTTER => Some(&DISC_PUTTER),
        ITEM_K98 => Some(&K98),
        _ => None,
    }
}

/// How much slower the player of `item` (in hand, or 0 for none) walks with `buttons`: only a gun or a
/// launcher slows its holder, and only while aim is held. Applied to walk, run and crouch speed alike.
pub fn aim_speed_scale(item: u8, buttons: u32) -> f32 {
    match def(item) {
        Some(d) if matches!(d.kind, ItemKind::Gun | ItemKind::Launcher) && buttons & crate::consts::BUTTON_ALT != 0 => d.aim_speed,
        _ => 1.0,
    }
}

/// Whether `item` in hand leaves none for ski poles: anything that shoots.
pub fn fills_hands(item: u8) -> bool {
    def(item).is_some_and(|d| matches!(d.kind, ItemKind::Gun | ItemKind::Launcher | ItemKind::Flare))
}

/// The hotbar index the input's `slot` picks, or `None` for `SLOT_NONE`.
pub fn hotbar_index(slot: u8) -> Option<usize> {
    (slot != SLOT_NONE).then(|| (slot as usize).min(HOTBAR_SLOTS - 1))
}

/// Ticks a bandage takes to apply.
pub const BANDAGE_TICKS: u32 = 2 * TICK_RATE;

/// Grenades: thrown along the look direction, they fall, bounce, and burst when the fuse runs out.
pub const GRENADE_SPEED: f32 = 21.0;
pub const GRENADE_FUSE_TICKS: u32 = 3 * TICK_RATE;
pub const GRENADE_BLAST_RADIUS: f32 = 5.0;
pub const GRENADE_DAMAGE: f32 = 100.0;
pub const GRENADE_KNOCK: f32 = 12.0;
/// How much of its speed a grenade keeps when it bounces.
pub const GRENADE_BOUNCE: f32 = 0.4;
/// A throw is aimed this far above the look direction, radians, so it arcs, and starts this far
/// in front of the eye, metres.
pub const GRENADE_LOFT: f32 = 0.15;
pub const GRENADE_MUZZLE: f32 = 0.6;
/// The fastest a grenade leaves a hand that throws it (a headset's, `ClientAim::speed`), m/s: a
/// little more than a throw along the look, for an arm swung hard.
pub const GRENADE_THROW_MAX: f32 = 26.0;
/// Collision radius of a grenade, metres.
pub const GRENADE_RADIUS: f32 = 0.1;
/// Grenades in flight at once, which bounds the projectile list: no other projectile counts towards it.
pub const MAX_GRENADES: usize = 16;

/// Flares: fired `FLARE_LOFT` radians above the look direction at `FLARE_SPEED` (the on-foot look
/// only reaches 0.6 up, and a flare wants to go high), they climb under gravity. Once falling their
/// parachute opens: the sink eases to `FLARE_SINK` and the sideways drift dies away at `FLARE_DRAG`
/// a second. They stop on whatever they meet and burn out `FLARE_BURN_TICKS` after firing, which
/// for a steep shot is still in the air.
pub const FLARE_SPEED: f32 = 55.0;
pub const FLARE_SINK: f32 = 2.5;
pub const FLARE_DRAG: f32 = 1.5;
pub const FLARE_BURN_TICKS: u32 = 20 * TICK_RATE;
pub const FLARE_LOFT: f32 = 0.6;
/// It leaves this far in front of the eye, metres, and is this big for collision.
pub const FLARE_MUZZLE: f32 = 0.6;
pub const FLARE_RADIUS: f32 = 0.1;
/// Flares burning at once. They burn long, so they get their own bound on top of the grenades'.
pub const MAX_FLARES: usize = 8;

/// FPV drones. One flies for `DRONE_ENERGY_TICKS` and no further than
/// `DRONE_RANGE` metres from its pilot's body. That is past `INTEREST_RADIUS`, as for the loitering drone below. It is
/// launched `DRONE_LAUNCH_AHEAD` metres in front of the eye and `DRONE_LAUNCH_UP` above it. In a battle its
/// pilot has another `DRONE_BACK_TICKS` after it is gone; anywhere else a soldier has one a life.
pub const DRONE_ENERGY_TICKS: u32 = 25 * TICK_RATE;
pub const DRONE_RANGE: f32 = 400.0;
pub const DRONE_BACK_TICKS: u32 = 30 * TICK_RATE;
pub const DRONE_LAUNCH_AHEAD: f32 = 1.0;
pub const DRONE_LAUNCH_UP: f32 = 0.5;
/// What its charge does when it goes off: on fire, on a hard hit, or on the ground after the link is lost.
pub const DRONE_BLAST_RADIUS: f32 = 4.0;
pub const DRONE_DAMAGE: f32 = 120.0;
pub const DRONE_KNOCK: f32 = 10.0;
/// The crater (radius, depth, metres) its charge digs on the ground, and its pop's.
pub const DRONE_CRATER: [f32; 2] = [3.2, 0.3];
pub const DRONE_POP_CRATER: [f32; 2] = [1.2, 0.15];
/// Shot down, it only pops.
pub const DRONE_POP_RADIUS: f32 = 1.5;
pub const DRONE_POP_DAMAGE: f32 = 20.0;
/// A contact that takes this much speed (m/s) out of a flown drone sets it off; a falling one goes off on any.
pub const DRONE_IMPACT_DV: f32 = 4.0;
/// A drone this close (metres) to the axis of a soldier's capsule sets itself off.
pub const DRONE_PROXIMITY: f32 = 0.7;
/// Ticks a drone that lost its link falls before it goes off by itself.
pub const DRONE_FALL_TICKS: u32 = 5 * TICK_RATE;

/// Loitering drones. One flies for `LOITER_ENERGY_TICKS` and no further than `LOITER_RANGE` from its
/// pilot's body. That is past `INTEREST_RADIUS`, so far out the pilot's body drops out of their own
/// snapshots; their client draws it from its own prediction while they fly, so it does not need them. It is launched `LOITER_LAUNCH_BACK` metres behind the eye (away from the look) and
/// `LOITER_LAUNCH_UP` above it, already cruising along the look.
pub const LOITER_ENERGY_TICKS: u32 = 60 * TICK_RATE;
pub const LOITER_RANGE: f32 = 600.0;
pub const LOITER_LAUNCH_BACK: f32 = 50.0;
pub const LOITER_LAUNCH_UP: f32 = 100.0;
/// Its warhead.
pub const LOITER_BLAST_RADIUS: f32 = 12.0;
pub const LOITER_DAMAGE: f32 = 300.0;
pub const LOITER_KNOCK: f32 = 25.0;
/// The crater (radius, depth, metres) its warhead digs on the ground, and its pop's.
pub const LOITER_CRATER: [f32; 2] = [9.6, 0.8];
pub const LOITER_POP_CRATER: [f32; 2] = [3.2, 0.3];
/// Shot down, its warhead only partly goes off.
pub const LOITER_POP_RADIUS: f32 = 4.0;
pub const LOITER_POP_DAMAGE: f32 = 60.0;
pub const LOITER_IMPACT_DV: f32 = 4.0;
pub const LOITER_PROXIMITY: f32 = 2.0;
pub const LOITER_FALL_TICKS: u32 = 8 * TICK_RATE;

/// Ground pickups. A player in `PICKUP_RADIUS` of one who presses use takes it.
pub const PICKUP_RADIUS: f32 = 2.0;
/// How long a taken pickup stays away.
pub const PICKUP_RESPAWN_TICKS: u32 = 30 * TICK_RATE;
/// Most pickups one snapshot lists: they are static, so the rest arrive as the player nears them.
pub const MAX_PICKUPS_PER_SNAPSHOT: usize = 24;

#[cfg(test)]
mod tests {
    use super::*;

    /// The item, vehicle, tree and cube material tables, and the scalar constants the client mirrors, as JSON, each
    /// table in its Rust order. `client/src/sim/tables.generated.json` holds the committed copy, which
    /// the client builds its tables from (`sim/items.ts`, `sim/vehicles.ts`, `world.ts`). After a change
    /// to a table, regenerate it with `UPDATE_PARITY=1 cargo test -p shared parity`.
    fn parity_json() -> String {
        let items: Vec<String> = (1..ITEM_COUNT)
            .map(|id| {
                let d = def(id).expect("every id below ITEM_COUNT is defined");
                let kind = match d.kind {
                    ItemKind::Gun => "gun",
                    ItemKind::Grenade => "grenade",
                    ItemKind::Heal => "heal",
                    ItemKind::Drone(_) => "drone",
                    ItemKind::Flare => "flare",
                    ItemKind::Build => "build",
                    ItemKind::Launcher => "launcher",
                    ItemKind::Club => "club",
                    ItemKind::Disc => "disc",
                };
                let stance = match d.stance {
                    Stance::Rifle => "rifle",
                    Stance::Pistol => "pistol",
                    Stance::Hold => "hold",
                    Stance::Shoulder => "shoulder",
                };
                let sound = match d.sound {
                    GunSound::Rifle => "rifle",
                    GunSound::Revolver => "revolver",
                    GunSound::Sniper => "sniper",
                    GunSound::Shotgun => "shotgun",
                };
                format!(
                    "    {{\"id\": {id}, \"name\": \"{}\", \"kind\": \"{kind}\", \"stance\": \"{stance}\", \"sound\": \"{sound}\", \"auto\": {}, \"damage\": {}, \"cooldownTicks\": {}, \"mag\": {}, \"reloadTicks\": {}, \"range\": {}, \"aimSpeed\": {}, \"scope\": {}, \"stack\": {}, \"weapon\": {}, \"projectile\": {}, \"pellets\": {}, \"falloffStart\": {}, \"falloffEnd\": {}, \"falloffMin\": {}, \"spread\": {}, \"recoilRise\": {}, \"recoilLeft\": {}, \"recoilJitter\": {}}}",
                    d.name, d.auto, d.damage, d.cooldown_ticks, d.mag, d.reload_ticks, d.range, d.aim_speed, d.scope, d.stack, d.weapon, d.projectile, d.pellets, d.falloff.start, d.falloff.end, d.falloff.min, d.spread, d.recoil.rise, d.recoil.left, d.recoil.jitter
                )
            })
            .collect();
        let vehicles: Vec<String> = crate::vehicles::VEHICLES
            .iter()
            .map(|d| {
                let [hx, hy, hz] = d.half_extents();
                let heads: Vec<String> = d.seat_heads.iter().map(|[x, y, z]| format!("[{x}, {y}, {z}]")).collect();
                let heads = heads.join(", ");
                let mount_seat = d.mount_seat.map_or("null".to_string(), |seat| {
                    let ([px, py, pz], [x, y, z]) = (seat.pivot, seat.head);
                    format!("{{\"seat\": {}, \"pivot\": [{px}, {py}, {pz}], \"head\": [{x}, {y}, {z}]}}", seat.seat)
                });
                let slits: Vec<String> = d.armor.slits(d.spec.solids).map(|slit| {
                    let ([x, y, z], [hx, hy, hz], [ox, oy, oz], [px, py, pz]) = (slit.centre, slit.half, slit.out, slit.pivot);
                    let seat = slit.seat.map_or("null".to_string(), |seat| seat.to_string());
                    format!("{{\"centre\": [{x}, {y}, {z}], \"half\": [{hx}, {hy}, {hz}], \"out\": [{ox}, {oy}, {oz}], \"turret\": {}, \"pivot\": [{px}, {py}, {pz}], \"seat\": {seat}}}", slit.turret)
                }).collect();
                let slits = slits.join(", ");
                let board = d.board.map_or("null".to_string(), |[x, y, z]| format!("[{x}, {y}, {z}]"));
                let gunners: Vec<String> = (0..d.seats).filter(|&seat| d.mounts.iter().any(|mount| mount.seat == seat)).map(|seat| seat.to_string()).collect();
                let gunners = gunners.join(", ");
                let rotor = d.spec.rotor.map_or("null".to_string(), |r| format!("{{\"hoverLever\": {}, \"leverRate\": {}, \"etlSpeed\": {}}}", r.hover_lever, r.lever_rate, r.etl_speed));
                let doors: Vec<String> = d.doors.iter().map(|door| {
                    let ([x, y, z], [sx, sy, sz], [px, py, pz]) = (door.hinge, door.spot(), door.pivot());
                    let hang = match door.hang {
                        crate::vehicles::Hang::Front => "front",
                        crate::vehicles::Hang::Roof { .. } => "roof",
                        crate::vehicles::Hang::Back => "back",
                    };
                    format!("{{\"seat\": {}, \"lastSeat\": {}, \"hinge\": [{x}, {y}, {z}], \"length\": {}, \"height\": {}, \"swing\": {}, \"spot\": [{sx}, {sy}, {sz}], \"pivot\": [{px}, {py}, {pz}], \"hang\": \"{hang}\"}}", door.seat, door.last_seat, door.length, door.height, door.swing)
                }).collect();
                let doors = doors.join(", ");
                // The rear car of a kind built of two: the client boards it, bends it and marks the ground under it.
                let rear = d.spec.rear.map_or("null".to_string(), |rear| {
                    let ([x, y, z], [jx, jy, jz]) = (rear.at, rear.joint);
                    format!("{{\"at\": [{x}, {y}, {z}], \"joint\": [{jx}, {jy}, {jz}], \"firstSeat\": {}}}", rear.first_seat)
                });
                let drive = match d.spec.drive {
                    crate::vehicles::Drive::All => "all",
                    crate::vehicles::Drive::Front => "front",
                    crate::vehicles::Drive::Rear => "rear",
                };
                format!(
                    "    {{\"kind\": {}, \"name\": \"{}\", \"hp\": {}, \"seats\": {}, \"halfExtents\": [{hx}, {hy}, {hz}], \"gun\": {}, \"arms\": {}, \"carWheels\": {}, \"trackHalf\": {}, \"axleZ\": {}, \"crew\": \"{}\", \"crewGuns\": {}, \"gunners\": [{gunners}], \"seatHeads\": [{}], \"mountSeat\": {mount_seat}, \"legged\": {}, \"tracked\": {}, \"towed\": {}, \"shedsTurret\": {}, \"drone\": {}, \"fists\": {}, \"folds\": {}, \"smoke\": {}, \"board\": {board}, \"rotor\": {rotor}, \"slits\": [{slits}], \"doors\": [{doors}], \"drive\": \"{drive}\", \"rear\": {rear}}}",
                    d.kind, d.name, d.hp, d.seats, d.gun(), d.arms(), d.car_wheels, d.track_half(), d.axle_z(), d.crew.name(), d.crew_guns, heads, d.body.legs > 0.0, d.spec.tracked(), d.body.towed, d.sheds_turret(), d.drone.is_some(), d.spec.arms.is_some(), d.folds.is_some(), d.mounts.iter().any(|mount| matches!(mount.fire, crate::mounts::Fire::Salvo { .. }))
                )
            })
            .collect();
        let tree_kinds: Vec<String> = crate::world::TREE_KINDS
            .iter()
            .map(|d| {
                format!(
                    "    {{\"kind\": {}, \"name\": \"{}\", \"radius\": {}, \"refHeight\": {}, \"radiusPctOfCrown\": {}, \"maxRadius\": {}, \"colliderHeightPct\": {}, \"destructible\": {}}}",
                    d.kind, d.name, d.radius, d.ref_height, d.radius_pct_of_crown, d.max_radius, d.collider_height_pct, d.destructible
                )
            })
            .collect();
        let line_kinds: Vec<String> = crate::world::LINE_KINDS.iter().map(|d| format!("    {{\"kind\": {}, \"height\": {}, \"half\": {}, \"step\": {}, \"wall\": {}}}", d.kind, d.height, d.half, d.step, d.wall)).collect();
        let grave_kinds: Vec<String> = crate::world::GRAVE_KINDS
            .iter()
            .map(|d| format!("    {{\"kind\": {}, \"name\": \"{}\", \"halfWidth\": {}, \"halfDepth\": {}, \"height\": {}}}", d.kind, d.name, d.half_width, d.half_depth, d.height))
            .collect();
        let materials: Vec<String> = crate::construct::MATERIALS
            .iter()
            .enumerate()
            .map(|(id, m)| format!("    {{\"id\": {id}, \"name\": \"{}\", \"hp\": {}, \"blastReach\": {}}}", m.name, m.hp, m.blast_reach))
            .collect();
        // Each value is printed from its own type, so an f32 0.15 stays 0.15 rather than 0.15000000596.
        let consts = [
            ("TICK_RATE", TICK_RATE.to_string()),
            ("HOTBAR_SLOTS", HOTBAR_SLOTS.to_string()),
            ("BANDAGE_TICKS", BANDAGE_TICKS.to_string()),
            ("GRENADE_SPEED", GRENADE_SPEED.to_string()),
            ("GRENADE_FUSE_TICKS", GRENADE_FUSE_TICKS.to_string()),
            ("GRENADE_BLAST_RADIUS", GRENADE_BLAST_RADIUS.to_string()),
            ("GRENADE_LOFT", GRENADE_LOFT.to_string()),
            ("GRENADE_MUZZLE", GRENADE_MUZZLE.to_string()),
            ("GRENADE_RADIUS", GRENADE_RADIUS.to_string()),
            ("GRENADE_BOUNCE", GRENADE_BOUNCE.to_string()),
            ("PICKUP_RADIUS", PICKUP_RADIUS.to_string()),
        ];
        let golf_meter: Vec<String> = crate::golf::meter_traces()
            .into_iter()
            .map(|(fire, struck)| {
                let strike = struck.map_or("null".to_string(), |(at, s)| format!("{{\"at\": {at}, \"power\": {}, \"curve\": {}, \"mishit\": {}}}", s.power, s.curve, s.mishit));
                format!("    {{\"fire\": \"{fire}\", \"strike\": {strike}}}")
            })
            .collect();
        let ranks: Vec<String> = crate::ranks::RANKS.iter().map(|rank| format!("    {{\"name\": \"{}\", \"merit\": {}}}", rank.name, rank.merit)).collect();
        let called: Vec<String> = crate::anatomy::CALLED.iter().map(|(part, word)| format!("    {{\"part\": {part}, \"word\": \"{word}\"}}")).collect();
        let standard: Vec<String> = STANDARD_LOADOUT.iter().map(u8::to_string).collect();
        let lines: Vec<String> = consts.iter().map(|(name, value)| format!("    \"{name}\": {value}")).collect();
        format!(
            "{{\n  \"items\": [\n{}\n  ],\n  \"vehicles\": [\n{}\n  ],\n  \"treeKinds\": [\n{}\n  ],\n  \"lineKinds\": [\n{}\n  ],\n  \"graveKinds\": [\n{}\n  ],\n  \"materials\": [\n{}\n  ],\n  \"golfMeter\": [\n{}\n  ],\n  \"ranks\": [\n{}\n  ],\n  \"called\": [\n{}\n  ],\n  \"standardLoadout\": [{}],\n  \"consts\": {{\n{}\n  }}\n}}\n",
            items.join(",\n"),
            vehicles.join(",\n"),
            tree_kinds.join(",\n"),
            line_kinds.join(",\n"),
            grave_kinds.join(",\n"),
            materials.join(",\n"),
            golf_meter.join(",\n"),
            ranks.join(",\n"),
            called.join(",\n"),
            standard.join(", "),
            lines.join(",\n")
        )
    }

    #[test]
    fn parity_fixture_matches_the_tables() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/src/sim/tables.generated.json");
        let actual = parity_json();
        if std::env::var_os("UPDATE_PARITY").is_some() {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, &actual).unwrap();
        }
        let committed = std::fs::read_to_string(&path).expect("client/src/sim/tables.generated.json; regenerate with UPDATE_PARITY=1");
        assert_eq!(committed, actual, "gameplay tables changed: regenerate client/src/sim/tables.generated.json with UPDATE_PARITY=1");
    }

    #[test]
    fn only_a_gun_with_aim_held_slows_its_holder() {
        use crate::consts::BUTTON_ALT;
        assert_eq!(aim_speed_scale(ITEM_AK5, 0), 1.0);
        assert_eq!(aim_speed_scale(ITEM_AK5, BUTTON_ALT), AK5.aim_speed);
        assert!(aim_speed_scale(ITEM_SNIPER, BUTTON_ALT) < aim_speed_scale(ITEM_REVOLVER, BUTTON_ALT));
        assert_eq!(aim_speed_scale(ITEM_GRENADE, BUTTON_ALT), 1.0);
        assert_eq!(aim_speed_scale(ITEM_CARL_GUSTAF, BUTTON_ALT), CARL_GUSTAF.aim_speed);
        assert_eq!(aim_speed_scale(ITEM_NONE, BUTTON_ALT), 1.0);
    }

    #[test]
    fn only_what_shoots_fills_the_hands() {
        for item in [ITEM_REVOLVER, ITEM_AK5, ITEM_FLARE, ITEM_CARL_GUSTAF, ITEM_AT_RIFLE] {
            assert!(fills_hands(item), "{item}");
        }
        for item in [ITEM_NONE, ITEM_GRENADE, ITEM_BANDAGE, ITEM_DRONE, ITEM_BRICKS] {
            assert!(!fills_hands(item), "{item}");
        }
    }

    #[test]
    fn slot_none_picks_no_slot() {
        assert_eq!(hotbar_index(SLOT_NONE), None);
        assert_eq!(hotbar_index(1), Some(1));
        assert_eq!(hotbar_index(200), Some(HOTBAR_SLOTS - 1));
    }

    #[test]
    fn damage_falls_off_with_distance_but_never_to_nothing() {
        let f = Falloff { start: 10.0, end: 50.0, min: 0.5 };
        assert_eq!(f.scale(0.0), 1.0);
        assert_eq!(f.scale(10.0), 1.0);
        assert!((f.scale(30.0) - 0.75).abs() < 1e-6);
        assert_eq!(f.scale(50.0), 0.5);
        assert_eq!(f.scale(500.0), 0.5);
        assert_eq!(Falloff::NONE.scale(1000.0), 1.0);
        assert_eq!(f.apply(100, 50.0), 50);
        assert_eq!(f.apply(1, 50.0), 1);
        assert_eq!(f.apply(0, 50.0), 0);
        // Two pulls' worth of close-range pellets are lethal; ten from beyond the edge of the range are not.
        let gun = def(ITEM_SHOTGUN).unwrap();
        let close = u32::from(gun.damage) * u32::from(gun.pellets);
        assert!(2 * close >= u32::from(crate::consts::PLAYER_MAX_HP));
        let far = u32::from(gun.falloff.apply(gun.damage, gun.range)) * u32::from(gun.pellets);
        assert!(far < u32::from(crate::consts::PLAYER_MAX_HP) / 2);
    }
}
