//! How what goes off looks: how much fire, sparks, smoke, earth and wreckage each kind of blast has and
//! the shape it throws them in, how far one blast differs from the next of its kind (`VARY`), which way
//! it goes (`facing`), which weapon goes off as which and how wide, and the light a blast throws on the
//! ground and what stands on it. Each client lays out its own particles from these (the browser's
//! `explosion.ts`, the Quest's `vkengine::effects::blast`, with fewer layers).

use shared::consts::{AP_BLAST_RADIUS, BOMB_RADIUS, CANNON_RADIUS, EXPLOSION_RADIUS, ROCKET_BLAST_RADIUS, TORPEDO_BLAST_RADIUS, WRECK_BLAST_RADIUS};
use shared::items::{DRONE_BLAST_RADIUS, GRENADE_BLAST_RADIUS, LOITER_BLAST_RADIUS};
use shared::protocol::*;
use shared::vehicles::{gmlrs::GMLRS_BLAST_RADIUS, missile::MISSILE_BLAST_RADIUS, mortar::MORTAR_RADIUS, titan::TITAN_ROUND_RADIUS};

/// The way a blast's fire swells and dies: which of the browser's books of frames it plays (`Flipbook`
/// in the engine). The Quest has no books, and draws a fire of its own for each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fire {
    /// High explosive: a ragged, spiky flash that is out almost at once and leaves dark smoke.
    Burst,
    /// A ball of burning gas that swells, rolls over and darkens to soot with fire left in its creases.
    Ball,
    /// Fuel going up: a slow, rolling cloud of orange fire that climbs into a cap and burns long.
    Fuel,
}

impl Fire {
    /// Its name in the browser's copy.
    pub fn name(self) -> &'static str {
        match self {
            Self::Burst => "burst",
            Self::Ball => "ball",
            Self::Fuel => "fuel",
        }
    }
}

/// How much of each layer a kind of blast has, and the shape it throws them in. The weights are
/// against a round figure: 1 is a middling blast's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blast {
    /// Its name in the browser's copy.
    pub name: &'static str,
    /// Fireball and flame, and the light of them.
    pub fire: f32,
    /// How its fire swells and dies.
    pub kind: Fire,
    /// How long its fireball lasts, from the flash to the last wisp of its soot, seconds, for a blast
    /// `SIZE_RADIUS` in radius (`Blast::slowed`).
    pub burn: f32,
    /// How far a jet of white-hot fire and sparks runs out of it the way it goes (`facing`), metres a
    /// metre of its radius; 0 for none.
    pub jet: f32,
    /// Sparks and embers thrown out.
    pub sparks: f32,
    /// The smoke that rises and stands after the fire.
    pub smoke: f32,
    /// How high that smoke climbs, metres a metre of its radius.
    pub column: f32,
    /// The colour of that smoke as it leaves the fire and as it thins, sRGB.
    pub smoke_colour: [u32; 2],
    /// The fingers of earth it throws up in a fan out of the ground, or of dust off what else it strikes.
    pub fingers: f32,
    /// How high they reach, metres a metre of its radius, and how wide the fan opens: 0 straight up in
    /// a column, 1 flat along the ground.
    pub fan: [f32; 2],
    /// Clods thrown up, and the skirt of dust along the ground.
    pub dirt: f32,
    /// Solid chunks and fragments that tumble clear of it. The Quest throws none yet.
    pub chunks: f32,
    /// Whether its dust goes out in an even ring and hangs after it, and a shockwave races over the
    /// ground. Not for a rapid-fire gun's small rounds, whose dust is thrown out in a ragged spray, or
    /// the same ring would repeat with every round and thirty would hang at once; nor for a cook-off.
    pub ring: bool,
    /// Whether it is a vehicle going up: soot and bits of metal where another throws earth.
    pub wreck: bool,
    /// The fewest and the most times something in it goes off again after it (`COOK_OFFS`).
    pub cooks: [u32; 2],
}

/// The smoke of high explosive on earth: near black with the soil in it, and grey-brown as it thins.
const DIRTY: [u32; 2] = [0x35302a, 0x8b857b];
/// Grey smoke, paler as it spreads and cools.
const GREY: [u32; 2] = [0x5a5855, 0xaaa8a4];
/// The pale smoke of a shaped charge or a small sharp one.
const PALE: [u32; 2] = [0x85827c, 0xc4c1ba];
/// Burning fuel and rubber: black, and never pale.
const BLACK: [u32; 2] = [0x0e0e0e, 0x464442];

impl Blast {
    /// A small sharp crack: a spiky flash, pale smoke, fragments, and gone.
    pub const GRENADE: Self = Self {
        name: "grenade",
        fire: 0.5,
        kind: Fire::Burst,
        burn: 1.2,
        jet: 0.0,
        sparks: 1.3,
        smoke: 0.8,
        column: 0.6,
        smoke_colour: PALE,
        fingers: 5.0,
        fan: [0.55, 0.6],
        dirt: 0.8,
        chunks: 0.8,
        ring: true,
        wreck: false,
        cooks: [0, 0],
    };
    /// A shaped charge: a jet of white fire out of it, a pale cloud, and little earth.
    pub const ROCKET: Self = Self {
        name: "rocket",
        fire: 0.8,
        kind: Fire::Ball,
        burn: 1.5,
        jet: 1.7,
        sparks: 1.6,
        smoke: 1.0,
        column: 0.8,
        smoke_colour: PALE,
        fingers: 4.0,
        fan: [0.6, 0.7],
        dirt: 0.7,
        chunks: 0.7,
        ring: true,
        wreck: false,
        cooks: [0, 0],
    };
    /// A gun's high explosive in the ground: a flash inside a tall ragged fan of earth, and dark smoke.
    pub const SHELL: Self = Self {
        name: "shell",
        fire: 0.6,
        kind: Fire::Burst,
        burn: 1.6,
        jet: 0.0,
        sparks: 1.3,
        smoke: 1.3,
        column: 1.0,
        smoke_colour: DIRTY,
        fingers: 9.0,
        fan: [1.5, 0.4],
        dirt: 1.6,
        chunks: 1.2,
        ring: true,
        wreck: false,
        cooks: [0, 0],
    };
    /// A mortar's bomb, from straight above: wide, round and low, more dust than flame.
    pub const MORTAR: Self = Self {
        name: "mortar",
        fire: 0.6,
        kind: Fire::Burst,
        burn: 1.5,
        jet: 0.0,
        sparks: 1.0,
        smoke: 1.4,
        column: 0.7,
        smoke_colour: GREY,
        fingers: 12.0,
        fan: [0.85, 0.65],
        dirt: 1.8,
        chunks: 1.1,
        ring: true,
        wreck: false,
        cooks: [0, 0],
    };
    /// A solid shot's little charge, or round shot's powder: a sharp crack, not a fireball.
    pub const CANNON: Self = Self {
        name: "cannon",
        fire: 0.3,
        kind: Fire::Burst,
        burn: 0.9,
        jet: 1.2,
        sparks: 1.8,
        smoke: 0.5,
        column: 0.7,
        smoke_colour: PALE,
        fingers: 4.0,
        fan: [0.9, 0.35],
        dirt: 0.6,
        chunks: 0.3,
        ring: true,
        wreck: false,
        cooks: [0, 0],
    };
    /// An autocannon's 20-40 mm rounds, landing several a second: sparks and a spit of earth, no ring.
    pub const AUTOCANNON: Self = Self {
        name: "autocannon",
        fire: 0.3,
        kind: Fire::Burst,
        burn: 1.1,
        jet: 0.0,
        sparks: 1.5,
        smoke: 0.4,
        column: 0.8,
        smoke_colour: GREY,
        fingers: 3.0,
        fan: [1.1, 0.35],
        dirt: 0.45,
        chunks: 0.2,
        ring: false,
        wreck: false,
        cooks: [0, 0],
    };
    /// A flying warhead with fuel left in it: a ball of fire with a jet through it, and a leaning column.
    pub const MISSILE: Self = Self {
        name: "missile",
        fire: 1.1,
        kind: Fire::Ball,
        burn: 1.9,
        jet: 1.3,
        sparks: 1.5,
        smoke: 1.5,
        column: 1.3,
        smoke_colour: GREY,
        fingers: 6.0,
        fan: [0.9, 0.5],
        dirt: 1.2,
        chunks: 1.2,
        ring: true,
        wreck: false,
        cooks: [0, 0],
    };
    /// A plane's bomb: a dome of fire, a wide skirt of dust and a tall column.
    pub const BOMB: Self = Self {
        name: "bomb",
        fire: 1.3,
        kind: Fire::Ball,
        burn: 2.1,
        jet: 0.0,
        sparks: 1.4,
        smoke: 1.7,
        column: 1.8,
        smoke_colour: DIRTY,
        fingers: 9.0,
        fan: [1.3, 0.55],
        dirt: 1.8,
        chunks: 1.5,
        ring: true,
        wreck: false,
        cooks: [0, 0],
    };
    /// A HIMARS's rocket: a bomb's, slower and bigger, under a column that stands with a cap on it.
    pub const HEAVY: Self = Self {
        name: "heavy",
        fire: 1.4,
        kind: Fire::Ball,
        burn: 2.3,
        jet: 0.0,
        sparks: 1.6,
        smoke: 2.0,
        column: 2.2,
        smoke_colour: DIRTY,
        fingers: 12.0,
        fan: [1.2, 0.5],
        dirt: 2.0,
        chunks: 1.6,
        ring: true,
        wreck: false,
        cooks: [0, 0],
    };
    /// A vehicle going up: a rolling fire of fuel under thick black smoke, little earth, and what is
    /// left in it going off after.
    pub const WRECK: Self = Self {
        name: "wreck",
        fire: 1.2,
        kind: Fire::Fuel,
        burn: 2.6,
        jet: 0.0,
        sparks: 1.1,
        smoke: 1.6,
        column: 1.7,
        smoke_colour: BLACK,
        fingers: 0.0,
        fan: [0.0, 0.0],
        dirt: 0.5,
        chunks: 1.0,
        ring: true,
        wreck: true,
        cooks: [1, 4],
    };
    /// Something left in a burning wreck going off: a puff of fire and a shower of sparks.
    pub const COOK_OFF: Self = Self {
        name: "cookOff",
        fire: 0.5,
        kind: Fire::Ball,
        burn: 1.6,
        jet: 1.6,
        sparks: 1.4,
        smoke: 0.3,
        column: 1.2,
        smoke_colour: BLACK,
        fingers: 0.0,
        fan: [0.0, 0.0],
        dirt: 0.1,
        chunks: 0.3,
        ring: false,
        wreck: true,
        cooks: [0, 0],
    };

    /// How many times longer all of a blast of `radius` metres takes than one of `SIZE_RADIUS`: by the
    /// root of its size, as what is thrown twice as high is in the air for the root of two as long. So a
    /// small blast snaps and a big one rolls.
    pub fn slowed(radius: f32) -> f32 {
        (radius / SIZE_RADIUS).sqrt()
    }
}

/// Every kind of blast.
pub const BLASTS: [Blast; 11] = [
    Blast::GRENADE,
    Blast::ROCKET,
    Blast::SHELL,
    Blast::MORTAR,
    Blast::CANNON,
    Blast::AUTOCANNON,
    Blast::MISSILE,
    Blast::BOMB,
    Blast::HEAVY,
    Blast::WRECK,
    Blast::COOK_OFF,
];

/// How far one blast differs from the next of its kind. Each range is the least and the most, rolled
/// once for the whole blast by each client for itself, so two shells in a row are not two copies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vary {
    /// How many times its kind's fire it has. The less it has, the darker its smoke.
    pub fire: [f32; 2],
    /// How many times as high its fan and its column reach.
    pub height: [f32; 2],
    /// How many times as wide its fan opens and its fireballs stand apart.
    pub spread: [f32; 2],
    /// How far it is thrown to one side more than another, against how far it is thrown at all.
    pub lopsided: [f32; 2],
    /// How many times as bright its smoke is.
    pub tint: [f32; 2],
}

pub const VARY: Vary = Vary { fire: [0.65, 1.35], height: [0.7, 1.4], spread: [0.75, 1.3], lopsided: [0.0, 0.55], tint: [0.7, 1.3] };

/// What goes off again in a burning wreck: when, after the wreck and no two at once, seconds; how big
/// it is against the wreck's blast; and how far from the middle of it, metres a metre of its radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CookOffs {
    pub after: [f32; 2],
    pub size: [f32; 2],
    pub off: f32,
}

pub const COOK_OFFS: CookOffs = CookOffs { after: [0.35, 2.4], size: [0.2, 0.4], off: 0.25 };

/// Higher over the ground than this, metres, a blast is on what stands there (a wall, a roof, a hull)
/// and not on the ground.
pub const STRUCK_HIGH: f32 = 1.2;

/// How far ahead a shell skimming in throws what is over the ground, against how far up, and how far up
/// it throws what is on a wall it meets, against how far back.
pub const THROWN: [f32; 2] = [0.55, 0.25];

/// Which way a blast goes, a unit vector (+Y up): what it throws up and the jet of its fire. `normal`
/// is the ground's under it, or `None` where it struck something standing `STRUCK_HIGH` over it, and
/// `lean` the way its shell flew over the ground (x, z), as long as the share of its flight that lay
/// along it. Off the ground it goes up and on ahead of the shell; off a wall or a hull, back the way the
/// shell came, and up for one that came from above.
pub fn facing(normal: Option<[f32; 3]>, lean: [f32; 2]) -> [f32; 3] {
    let way = match normal {
        Some([x, y, z]) => [x + lean[0] * THROWN[0], y, z + lean[1] * THROWN[0]],
        None => [-lean[0], 1.0 + THROWN[1] - lean[0].hypot(lean[1]), -lean[1]],
    };
    let length = way.iter().map(|c| c * c).sum::<f32>().sqrt().max(1e-6);
    way.map(|c| c / length)
}

/// A weapon that goes off where it lands: how far its blast reaches, metres, and how it looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeaponBlast {
    pub weapon: u8,
    pub radius: f32,
    pub blast: Blast,
}

const fn goes_off(weapon: u8, radius: f32, blast: Blast) -> WeaponBlast {
    WeaponBlast { weapon, radius, blast }
}

/// Each weapon that goes off where it lands.
pub const WEAPON_BLASTS: [WeaponBlast; 16] = [
    goes_off(WEAPON_ROCKET, ROCKET_BLAST_RADIUS, Blast::ROCKET),
    goes_off(WEAPON_GRENADE, GRENADE_BLAST_RADIUS, Blast::GRENADE),
    goes_off(WEAPON_SHELL, EXPLOSION_RADIUS, Blast::SHELL),
    goes_off(WEAPON_AP, AP_BLAST_RADIUS, Blast::CANNON),
    goes_off(WEAPON_MORTAR, MORTAR_RADIUS, Blast::MORTAR),
    // A Titan's rotary cannon's heavy round: a tank shell's, smaller.
    goes_off(WEAPON_ROTARY, TITAN_ROUND_RADIUS, Blast::SHELL),
    // Round shot: iron, and a little powder where it lands.
    goes_off(WEAPON_WRECK, WRECK_BLAST_RADIUS, Blast::WRECK),
    goes_off(WEAPON_DRONE, DRONE_BLAST_RADIUS, Blast::GRENADE),
    goes_off(WEAPON_LOITER, LOITER_BLAST_RADIUS, Blast::MISSILE),
    goes_off(WEAPON_MISSILE, MISSILE_BLAST_RADIUS, Blast::MISSILE),
    goes_off(WEAPON_GMLRS, GMLRS_BLAST_RADIUS, Blast::HEAVY),
    goes_off(WEAPON_AUTOCANNON, CANNON_RADIUS, Blast::AUTOCANNON),
    // A turret torn off its ring goes off as a cannon's shot does.
    goes_off(WEAPON_TURRET, CANNON_RADIUS, Blast::CANNON),
    goes_off(WEAPON_BOMB, BOMB_RADIUS, Blast::BOMB),
    // A hen's egg goes off like a plane's bomb, and as wide.
    goes_off(WEAPON_EGG, BOMB_RADIUS, Blast::BOMB),
    // An Anvil's torpedo: as a tank's shell.
    goes_off(WEAPON_TORPEDO, TORPEDO_BLAST_RADIUS, Blast::SHELL),
];

/// How weapon `weapon` goes off where it lands, or `None` for one that does not burst (a round
/// striking, a crash).
pub fn blast_of(weapon: u8) -> Option<WeaponBlast> {
    WEAPON_BLASTS.iter().find(|blast| blast.weapon == weapon).copied()
}

/// A light a blast throws for a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlastLight {
    /// Its colour, sRGB.
    pub colour: u32,
    /// Its strength, before it is scaled by the blast's size (`size_of`) and, if `by_fire`, by its fire.
    pub strength: f32,
    /// Whether it is the fire's: its strength goes with the blast's fire, up to one and a half times,
    /// and it lasts as the fire does.
    pub by_fire: bool,
    /// How far it reaches, metres a metre of the blast's radius.
    pub reach: f32,
    /// How long it lasts, seconds; if `by_fire`, for a fire that burns `BURN` seconds.
    pub life: f32,
    /// How high over the blast it is: metres, and metres a metre of the blast's radius.
    pub rise: [f32; 2],
}

/// The flash of a blast, which lights the ground and what stands on it.
pub const FLASH: BlastLight = BlastLight { colour: 0xffa040, strength: 5.0, by_fire: false, reach: 8.0, life: 0.6, rise: [1.5, 0.0] };
/// The fire burning on after the flash: a dimmer, redder light from inside it, on its own smoke and the
/// ground under it.
pub const AFTERGLOW: BlastLight = BlastLight { colour: 0xff7a28, strength: 1.8, by_fire: true, reach: 4.0, life: 1.6, rise: [0.0, 0.4] };
/// The size of blast that `Blast::burn` is of, metres; and a blast's lights are as strong as its radius
/// over it, held between `SIZE_BOUNDS`.
pub const SIZE_RADIUS: f32 = 5.0;
pub const SIZE_BOUNDS: [f32; 2] = [0.6, 2.0];
/// How long the fire burns that `AFTERGLOW`'s life is for, seconds.
pub const BURN: f32 = 2.0;

/// A light at a height over what it is round, of a colour, strength and reach, for a time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lit {
    /// How high over the blast it is, metres.
    pub rise: f32,
    /// Its colour, sRGB.
    pub colour: u32,
    pub strength: f32,
    /// How far it reaches, metres.
    pub reach: f32,
    /// How long it lasts, seconds.
    pub life: f32,
}

impl BlastLight {
    /// This light as a blast of `radius` metres with `blast`'s layers throws it (the browser's
    /// `blastLights` in `render/looks.ts`).
    pub fn of(&self, radius: f32, blast: &Blast) -> Lit {
        let size = (radius / SIZE_RADIUS).clamp(SIZE_BOUNDS[0], SIZE_BOUNDS[1]);
        let fire = if self.by_fire { blast.fire.min(1.5) } else { 1.0 };
        let life = if self.by_fire { self.life * blast.burn * Blast::slowed(radius) / BURN } else { self.life };
        Lit { rise: self.rise[0] + self.rise[1] * radius, colour: self.colour, strength: self.strength * size * fire, reach: self.reach * radius, life }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_goes_off_has_one_blast_and_a_round_striking_none() {
        for (k, blast) in WEAPON_BLASTS.iter().enumerate() {
            assert!(WEAPON_BLASTS[..k].iter().all(|other| other.weapon != blast.weapon), "weapon {} twice", blast.weapon);
            assert!(blast.radius > 0.0);
        }
        assert_eq!(blast_of(WEAPON_SHELL).map(|blast| blast.blast), Some(Blast::SHELL));
        assert_eq!(blast_of(WEAPON_BULLET), None);
        assert!(BLASTS.iter().filter(|blast| !blast.ring).eq([&Blast::AUTOCANNON, &Blast::COOK_OFF]), "only an autocannon's rounds and what goes off in a wreck throw no ring");
    }

    #[test]
    fn a_blast_goes_on_ahead_of_a_shell_off_the_ground_and_back_the_way_it_came_off_a_wall() {
        let up = Some([0.0, 1.0, 0.0]);
        assert_eq!(facing(up, [0.0, 0.0]), [0.0, 1.0, 0.0]);
        let skimmed = facing(up, [1.0, 0.0]);
        assert!(skimmed[0] > 0.4 && skimmed[1] > 0.8, "{skimmed:?}");
        let wall = facing(None, [1.0, 0.0]);
        assert!(wall[0] < -0.9 && wall[1] > 0.0, "{wall:?}");
        // A bomb on a roof goes up off it.
        assert_eq!(facing(None, [0.0, 0.0]), [0.0, 1.0, 0.0]);
    }
}
