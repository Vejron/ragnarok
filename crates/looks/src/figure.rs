//! How someone on foot is drawn from the soldier's file, `player.glb` (the browser's
//! `render/character.ts`; the Quest's `quest/figures.rs` and `models.rs`): the body each kind of person
//! wears and the tones and colours they come in, picked by their id the same way in both clients; what
//! is drawn in their hands; the pace of each stride, how hard its feet come down and how fast the clips
//! blend; and how far off a coarser body is drawn. The blending itself is written in each client.
//!
//! The names here are the file's: its bodies (`tools/character/people.py`), its skins and its clips
//! (`build_character.py`). The Quest's tests read the file and find every one.

use crate::ByClient;
use shared::consts::{KIND_CIVILIAN, KIND_COMMANDER, KIND_MEDIC, KIND_OFFICER, KIND_SOLDIER, KIND_ZOMBIE};
use shared::items::{ITEM_AK5, ITEM_AT_RIFLE, ITEM_BANDAGE, ITEM_BRICKS, ITEM_CARL_GUSTAF, ITEM_FLARE, ITEM_GRENADE, ITEM_K98, ITEM_REVOLVER, ITEM_SHOTGUN, ITEM_SNIPER};

/// What a kind of person wears (`Look` in the browser, PEOPLE.md): its name, and the bodies of
/// the file one of them is drawn in, picked by their id (`SALT_BODY`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct People {
    pub name: &'static str,
    pub bodies: &'static [&'static str],
}

/// A soldier's coat in their player's colour (`coat`), its lace and crossed belts, and a helmet with a band of the
/// coat's cloth round it.
pub const SOLDIER: People = People { name: "soldier", bodies: &["body_soldier_man"] };
/// An army officer's: a soldier's coat, with a peaked cap of its cloth.
pub const COMMANDER: People = People { name: "commander", bodies: &["body_commander_man"] };
/// A police officer's cap and hi-vis vest.
pub const OFFICER: People = People { name: "officer", bodies: &["body_officer_man", "body_officer_woman"] };
/// An ambulance medic's vest.
pub const MEDIC: People = People { name: "medic", bodies: &["body_medic_man", "body_medic_woman"] };
/// A civilian's own clothes, six cuts of them. A zombie wears one too, in rags.
pub const CIVILIAN: People = People {
    name: "civilian",
    bodies: &["body_civilian_tee", "body_civilian_jacket", "body_civilian_shirt", "body_civilian_blouse", "body_civilian_sport", "body_civilian_jeans"],
};
/// Every kind of person.
pub const PEOPLE: [People; 5] = [SOLDIER, COMMANDER, OFFICER, MEDIC, CIVILIAN];

/// What someone of entity kind `kind` wears: a soldier's uniform unless they are a civilian, a zombie
/// (a civilian's clothes), an army officer, a police officer or a medic.
pub fn people_of(kind: u8) -> People {
    match kind {
        KIND_CIVILIAN | KIND_ZOMBIE => CIVILIAN,
        KIND_COMMANDER => COMMANDER,
        KIND_OFFICER => OFFICER,
        KIND_MEDIC => MEDIC,
        _ => SOLDIER,
    }
}

/// The bodies that are women's, who wear a woman's skin.
pub const WOMEN: [&str; 5] = ["body_officer_woman", "body_medic_woman", "body_civilian_blouse", "body_civilian_sport", "body_civilian_jeans"];
/// The skin tones, each a skin of the file for a man and a woman (`skin_<tone>_<sex>`).
pub const TONES: [&str; 3] = ["light", "medium", "dark"];
/// The colours a civilian's top comes in, sRGB: muted, as people dress.
pub const CIVILIAN_TOPS: [u32; 12] = [0x2f4a6d, 0x8c2f2f, 0xc29a3a, 0x5d6066, 0x3d5a3d, 0xb8a888, 0x2b2c30, 0x7a9cc0, 0x6b4a6e, 0xa0522d, 0xd8d4c8, 0x1f5f6b];
/// The cloth a soldier's coat is dyed for some of the players' colours (`PLAYER_COLORS` in the browser's
/// `profile.ts` and the Quest's `menu.rs`), sRGB: the two sides' in a battle, whose own coral and bright blue are
/// for the maps and the bars. Every other is dyed as it is.
pub const COATS: [(u32, u32); 2] = [(0xff5a5f, 0xc0281f), (0x3a86ff, 0x2350a8)];
/// What a blue coat's lace, belts and cuffs are, sRGB, over the picture's own shade: any other's are white.
pub const COAT_YELLOW: u32 = 0xf2b632;
/// A zombie's rags, whatever colour they had, sRGB.
pub const ZOMBIE_RAGS: u32 = 0x4a4636;
/// The grey-green a zombie's skin is tinted, and the dirt its kit and shoes are dulled with, sRGB.
pub const ZOMBIE_SKIN: u32 = 0x9db08a;
pub const ZOMBIE_DIRT: u32 = 0xa89e8a;

/// The spreads `pick` chooses a person's body, a civilian's top and a skin tone by, so they vary apart.
pub const SALT_BODY: u32 = 1;
pub const SALT_TOP: u32 = 4;
pub const SALT_TONE: u32 = 6;

/// One of `n` choices for person `id`, a different spread for each `salt`. The browser's `pick` does the
/// same in 32-bit integers, held to `PICK_CASES`.
pub const fn pick(id: u32, salt: u32, n: u32) -> u32 {
    let mut h = id.wrapping_add(1).wrapping_mul(0x9e37_79b1) ^ salt.wrapping_add(1).wrapping_mul(0x85eb_ca6b);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h % n
}

/// People and choices the browser's `pick` is checked against: id, salt and how many to choose from.
/// The last ids are past what fits in 31 bits.
pub const PICK_CASES: [(u32, u32, u32); 8] = [(0, 4, 12), (1, 4, 12), (7, 1, 6), (123_456, 4, 12), (4_000_000_000, 1, 6), (u32::MAX, 6, 3), (2_147_483_648, 1, 2), (99, 6, 3)];

/// The body someone of kind `kind` with id `id` wears.
pub fn body(kind: u8, id: u32) -> &'static str {
    let bodies = people_of(kind).bodies;
    bodies[pick(id, SALT_BODY, bodies.len() as u32) as usize]
}

/// Whether `body` is a woman's.
pub fn woman(body: &str) -> bool {
    WOMEN.contains(&body)
}

/// The index in `TONES` of the skin tone of person `id`.
pub const fn tone(id: u32) -> usize {
    pick(id, SALT_TONE, TONES.len() as u32) as usize
}

/// The colour the coat of a player of `colour` is dyed, both sRGB (`COATS`).
pub fn coat(colour: u32) -> u32 {
    COATS.iter().find(|(own, _)| *own == colour).map_or(colour, |(_, cloth)| *cloth)
}

/// What is tinted onto the outfit of someone of kind `kind` with id `id`, sRGB: a soldier's and an army
/// officer's coat for their player's `colour` (`coat`), a civilian's top in a colour of their own
/// and a zombie's rags. A police officer's or a medic's uniform is drawn as it is (`None`).
pub fn top(kind: u8, id: u32, colour: u32) -> Option<u32> {
    match kind {
        KIND_SOLDIER | KIND_COMMANDER => Some(coat(colour)),
        KIND_CIVILIAN => Some(CIVILIAN_TOPS[pick(id, SALT_TOP, CIVILIAN_TOPS.len() as u32) as usize]),
        KIND_ZOMBIE => Some(ZOMBIE_RAGS),
        _ => None,
    }
}

/// The node of the file drawn in the hands of someone holding each item (`ITEM_*`) that shows: a flare
/// gun has a pistol grip and borrows the revolver, and bricks are a block in the hand as a bandage is.
pub const WEAPONS: [(u8, &str); 11] = [
    (ITEM_AK5, "weapon_ak5"),
    (ITEM_SNIPER, "weapon_sniper"),
    (ITEM_REVOLVER, "weapon_revolver"),
    (ITEM_SHOTGUN, "weapon_shotgun"),
    (ITEM_GRENADE, "weapon_grenade"),
    (ITEM_BANDAGE, "weapon_bandage"),
    (ITEM_FLARE, "weapon_revolver"),
    (ITEM_BRICKS, "weapon_bandage"),
    (ITEM_CARL_GUSTAF, "weapon_carl_gustaf"),
    (ITEM_AT_RIFLE, "weapon_at_rifle"),
    (ITEM_K98, "weapon_k98"),
];

/// The node drawn in the hands of someone holding `item`, for an item that shows.
pub fn weapon_of(item: u8) -> Option<&'static str> {
    WEAPONS.iter().find(|(held, _)| *held == item).map(|(_, node)| *node)
}

/// The ground speed at which each stride clip's feet stop sliding, m/s, by the clip's name before its
/// hold's prefix, or by its whole name where the empty-handed stance steps in a clip of its own: the
/// stride keeps pace with the ground at that speed. The walk (a jog), the run (a sprint) and the crouch
/// are Mixamo's, in eight ways each, and step at one pace whichever way they go; the build prints them
/// (`SPEED ...`) from how far Mixamo's hips go over a cycle, scaled to our legs. The crawl is our own:
/// lying flat its slide hardly shows, and one cycling at the knees' 0.4 m/s looks frantic, so it keeps a
/// steady pull at prone speed. A ski's is the ground one cycle of the arms covers, the ski just sliding.
pub const PACES: [(&str, f32); 39] = [
    ("walk_fwd", 4.47),
    ("walk_fwd_right", 4.47),
    ("walk_right", 4.47),
    ("walk_back_right", 4.47),
    ("walk_back", 4.47),
    ("walk_back_left", 4.47),
    ("walk_left", 4.47),
    ("walk_fwd_left", 4.47),
    ("free_walk_fwd", 4.04),
    ("free_walk_right", 4.2),
    ("free_walk_back", 1.96),
    ("free_walk_left", 4.18),
    ("run_fwd", 6.71),
    ("run_fwd_right", 6.71),
    ("run_right", 6.71),
    ("run_back_right", 6.71),
    ("run_back", 6.71),
    ("run_back_left", 6.71),
    ("run_left", 6.71),
    ("run_fwd_left", 6.71),
    ("ski_stride", 4.2),
    ("ski_pole", 9.0),
    ("ski_climb", 1.5),
    ("ski_stride_hard", 3.4),
    ("ski_pole_hard", 7.0),
    ("armed_skate", 3.0),
    ("armed_climb", 1.5),
    ("crouch_fwd", 1.9),
    ("crouch_fwd_right", 1.9),
    ("crouch_right", 1.9),
    ("crouch_back_right", 1.9),
    ("crouch_back", 1.9),
    ("crouch_back_left", 1.9),
    ("crouch_left", 1.84),
    ("crouch_fwd_left", 1.9),
    ("crawl_fwd", 0.7),
    ("crawl_back", 0.7),
    ("crawl_left", 0.7),
    ("crawl_right", 0.7),
];

/// The pace of stride clip `clip` by its whole name, or else by its name before `prefix`, its hold's;
/// or `None` for a clip that is not a stride.
pub fn pace_of(clip: &str, prefix: &str) -> Option<f32> {
    let pace = |wanted: &str| PACES.iter().find(|(name, _)| *name == wanted).map(|(_, pace)| *pace);
    pace(clip).or_else(|| clip.strip_prefix(prefix).and_then(pace))
}

/// How hard someone's feet come down, 0 to 1: walking, running, crouched and crawling, by the share of
/// the stride each has, and a zombie's heavy drag.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hard {
    pub walk: f32,
    pub run: f32,
    pub crouch: f32,
    pub crawl: f32,
    pub zombie: f32,
}

pub const HARD: Hard = Hard { walk: 0.5, run: 1.0, crouch: 0.25, crawl: 0.0, zombie: 0.7 };
/// Where in a stride each foot comes down, 0 to 1 (`gait` in `build_character.py` lifts a foot while its
/// cosine is positive); a zombie's shamble drags them down at the same two.
pub const FOOTFALLS: [f32; 2] = [0.25, 0.75];
/// A foot comes down only with at least this share of the weight on the strides, and with no more than
/// `STEP_AIR` of it in the air.
pub const STEP_FEET: f32 = 0.4;
pub const STEP_AIR: f32 = 0.5;
/// A zombie shambling slower than this drags no feet, m/s.
pub const ZOMBIE_STEPS_FROM: f32 = 0.2;

/// How someone's clips blend as they move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gait {
    /// Below this over the ground, m/s, someone stands still, and from `full_step` they are all stride.
    pub still: f32,
    pub full_step: f32,
    /// From walking to running: the stride is all a walk below `walk` m/s over the game's walking speed
    /// and all a run above `run` under its running speed.
    pub walk: f32,
    pub run: f32,
    /// How fast a clip's weight goes to where it is wanted, and the air, the crouch, lying down, sliding
    /// and the fall with their own, each a share closed a second. Getting down onto the belly is slower
    /// than a crouch, so it reads as a movement.
    pub blend: f32,
    pub air: f32,
    pub crouch: f32,
    pub lie: f32,
    pub slide: f32,
    pub fall: f32,
    /// A clip switched for another far from the camera (a new way to step in, a stance, a jump, the
    /// crouch, starting or stopping) is blended in at `switch` a second rather than `blend`, for as long
    /// as that takes. Near the camera it switches at once and the inertia eases it out.
    pub switch: f32,
    /// A stride keeps to the way it steps in until where it goes is `way_hold` radians past halfway to
    /// another way, so going along the line between two it does not flick from one to the other.
    pub way_hold: f32,
    /// Leaving the ground faster than this upwards, m/s, springs off in `jump_start`; walking off a
    /// ledge does not.
    pub takeoff_vy: f32,
    /// Falling faster than this, m/s, or off the ground for longer than `freefall_after` seconds, is a
    /// freefall and no jump.
    pub freefall_vy: f32,
    pub freefall_after: f32,
    /// Standing still, the legs stay put until the look has turned this far from them, radians, then
    /// turn to it at `turn_rate` a second until within `twist_settled`.
    pub twist_limit: f32,
    pub twist_settled: f32,
    pub turn_rate: f32,
    /// How fast the feet step sideways for each radian a second the legs turn on the spot, m/s.
    pub step_per_turn: f32,
    /// Lying further down than this, 0 to 1, the legs are free to turn with the look.
    pub lying: f32,
}

pub const GAIT: Gait = Gait {
    still: shared::consts::STILL_SPEED,
    full_step: 1.4,
    walk: 0.4,
    run: 0.6,
    blend: 12.0,
    air: 10.0,
    crouch: 10.0,
    lie: 5.0,
    slide: 14.0,
    fall: 4.0,
    switch: 25.0,
    way_hold: 0.14,
    takeoff_vy: 2.0,
    freefall_vy: 9.0,
    freefall_after: 0.9,
    twist_limit: 1.0,
    twist_settled: 0.08,
    turn_rate: 9.0,
    step_per_turn: 0.35,
    lying: 0.3,
};

/// How someone swims.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swim {
    /// Through the water slower than `still`, m/s, they tread it (or hang under it), and from `full` all
    /// stroke.
    pub still: f32,
    pub full: f32,
    /// The water one stroke of `swim_fwd` and `dive_fwd` covers, metres (the animation library's front
    /// crawl, `STROKE swim_fwd` from the build), and the slowest the arms go, m/s.
    pub stroke: f32,
    pub pace: f32,
}

pub const SWIM: Swim = Swim { still: 0.3, full: 1.2, stroke: 2.8, pace: 0.6 };

/// The ground one shamble of a zombie covers in a second of its clip, m/s (`SPEED zombie_walk` from the
/// build).
pub const ZOMBIE_WALK_SPEED: f32 = 1.02;
/// How far back the model is drawn lying down, metres: the crawl clips lie face down from the feet at
/// the model's origin, with the hips this far ahead of them (`crawl_idle`). Moved back by this, the hips
/// are over the capsule's centre and the head at the front, where the lying hurtbox and the eye have them.
pub const LIE_BACK: f32 = 0.901;
/// How far over the model's origin the head's middle is in the `sit` clip, metres, and how far behind
/// it (`HEAD sit` from the build): a sitter is placed so that their head lands on the seat's head point.
pub const SIT_HEAD: f32 = 1.162;
pub const SIT_HEAD_BACK: f32 = 0.008;
/// How far over the model's origin the head's middle is standing, metres (`HEAD idle`): one standing in
/// a seat, at a roof gun, is placed by it.
pub const STAND_HEAD: f32 = 1.521;

/// Where a body is drawn coarser (`<body>_lod1`, then `_lod2`, people.py's `LODS`), metres from the eye,
/// and over how many metres the browser dithers one into the next; the Quest switches at once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    pub from: ByClient<f32>,
    pub fade: f32,
}

/// The Quest draws its coarser bodies nearer, for its GPU, as it does its trees.
pub const LEVELS: [Level; 2] = [Level { from: ByClient { browser: 60.0, quest: 25.0 }, fade: 6.0 }, Level { from: ByClient { browser: 120.0, quest: 70.0 }, fade: 10.0 }];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_persons_body_tone_and_top_are_picked_by_their_id_the_same_way_every_time() {
        let picked: Vec<u32> = PICK_CASES[..5].iter().map(|&(id, salt, n)| pick(id, salt, n)).collect();
        assert_eq!(picked, [2, 9, 4, 9, 5]);
        assert_eq!(top(KIND_CIVILIAN, 0, 0xff0000), Some(CIVILIAN_TOPS[2]));
        assert_eq!(top(KIND_SOLDIER, 0, 0x00ff00), Some(0x00ff00));
        assert_eq!(top(KIND_SOLDIER, 0, COATS[0].0), Some(COATS[0].1));
        assert_eq!(top(KIND_COMMANDER, 0, COATS[1].0), Some(COATS[1].1));
        assert_eq!(top(KIND_ZOMBIE, 0, 0xff0000), Some(ZOMBIE_RAGS));
        assert_eq!(top(KIND_MEDIC, 0, 0xff0000), None);
        assert!(CIVILIAN.bodies.contains(&body(KIND_ZOMBIE, 7)), "a zombie wears a civilian's clothes");
    }

    #[test]
    fn a_stride_runs_faster_than_it_walks() {
        for way in ["fwd", "fwd_right", "right", "back_right", "back", "back_left", "left", "fwd_left"] {
            let (walk, run) = (pace_of(&format!("walk_{way}"), "").unwrap(), pace_of(&format!("run_{way}"), "").unwrap());
            assert!(run > walk, "{way}");
            assert_eq!(pace_of(&format!("pistol_walk_{way}"), "pistol_"), Some(walk), "{way}");
        }
        assert_eq!(pace_of("free_walk_back", "free_"), Some(1.96));
        assert_eq!(pace_of("free_walk_fwd_left", "free_"), pace_of("walk_fwd_left", ""));
        assert_eq!(pace_of("idle", ""), None);
    }
}
