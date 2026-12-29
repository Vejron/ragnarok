//! The state the game loop owns: the components of the ECS entities and the `World` that holds them,
//! and the `Command`/`Outgoing` messages the sessions exchange with it.

use shared::armor::PARTS;
use super::*;
use bevy_ecs::message::{Message, Messages};
use shared::mounts::{MountDef, Show};
use shared::quant::{from_mrad, to_cm};
use shared::vehicles::MAX_DOORS;
pub use crate::profile::Profile;

pub enum Command {
    /// Admit a player with their chosen settings. Replies with its entity id, or `None` when the
    /// room is full.
    Join { outbox: mpsc::Sender<Outgoing>, reply: oneshot::Sender<Option<u32>>, profile: Profile },
    Leave(u32),
    /// Input frames, with the tick of the newest snapshot the client says it holds.
    Input(u32, u32, Vec<InputFrame>),
    /// Voice signaling from the first player for the second, relayed as is.
    Rtc { from: u32, to: u32, kind: u8, json: String },
    /// Where a Titan's pilot wants its fists.
    Hands(u32, ClientHands),
    /// Where a player holds their gun in their own hands.
    Aim(u32, ClientAim),
    /// A tap on a player's delivery phone (GAME-MODES.md#deliveries), sent on their signaling stream.
    Phone(u32, shared::protocol::Phone),
    /// The statistics of signed-in account `account` as they stand, if they are playing now.
    Stats { account: String, reply: oneshot::Sender<Option<crate::accounts::Stats>> },
    /// Put the world back as it was when the server started (SERVER-PERFORMANCE.md#the-load-test): the loop's to act on
    /// (`run`), which builds the game anew.
    Reset,
}

#[derive(Clone, Debug)]
pub enum Outgoing {
    /// Unreliable and unordered: snapshots.
    Datagram(Bytes),
    /// Reliable and in order, on the session's one stream: welcome, kills, what the world lost.
    Reliable(Bytes),
}

/// Where a seated player sits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seat {
    pub vehicle: u32,
    /// 0 is the driver.
    pub index: usize,
    /// Flown from afar (a drone): the body stays where it stood, frozen but in the world.
    pub remote: bool,
    /// For a remote seat flown from another vehicle's seat (a missile fired from a submarine): that
    /// vehicle and seat. The body stays in it, out of the world, and goes back to it when the flight ends.
    pub from: Option<(u32, usize)>,
}

/// Where a soldier riding a ski lift sits: the lift (`WorldFile::lifts`), the chair and the place on
/// it (0 on the left).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiftRide {
    pub lift: u16,
    pub chair: u16,
    pub seat: u8,
}

/// The hands of an ape a soldier is gripped by (APE.md).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grip {
    pub ape: u32,
    /// What its left and its right hand hold of the soldier: `PART_HEAD`, `PART_TORSO` or a `LIMB_*`.
    pub parts: [Option<u8>; 2],
    /// The hand the soldier hangs from: 0 is its left.
    pub anchor: u8,
}

/// The fist of a Titan a soldier is held in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fist {
    pub titan: u32,
    /// 0 is its left hand.
    pub hand: u8,
}

/// A hotbar of `items`, one a slot, with full magazines and full stacks. `ITEM_NONE` is an empty slot.
pub fn hotbar_of(items: [u8; HOTBAR_SLOTS]) -> [ItemSlot; HOTBAR_SLOTS] {
    items.map(|item| def(item).map_or(ItemSlot::default(), |d| ItemSlot { item, count: d.stack, ammo: d.mag }))
}

/// What a player holds at the start of every life unless they chose otherwise: the AK5 and the sniper
/// rifle, a flare gun, an FPV drone and bricks to build with. The loitering drone is found lying about.
pub fn starting_hotbar() -> [ItemSlot; HOTBAR_SLOTS] {
    hotbar_of(STANDARD_LOADOUT)
}

/// What a bot carries: hand grenades in place of the drone, which only an operator flies.
const BOT_LOADOUT: [u8; HOTBAR_SLOTS] = [shared::items::ITEM_AK5, shared::items::ITEM_SNIPER, shared::items::ITEM_FLARE, shared::items::ITEM_GRENADE, shared::items::ITEM_BRICKS];

pub fn rifle_hotbar() -> [ItemSlot; HOTBAR_SLOTS] {
    hotbar_of(BOT_LOADOUT)
}

/// The same with a K98 in place of the AK5.
pub fn k98_hotbar() -> [ItemSlot; HOTBAR_SLOTS] {
    hotbar_of(BOT_LOADOUT.map(|item| if item == shared::items::ITEM_AK5 { shared::items::ITEM_K98 } else { item }))
}

/// The same for a bot that is to fight tanks: a Carl Gustaf in place of the flare gun.
pub fn anti_tank_hotbar() -> [ItemSlot; HOTBAR_SLOTS] {
    hotbar_of(BOT_LOADOUT.map(|item| if item == shared::items::ITEM_FLARE { shared::items::ITEM_CARL_GUSTAF } else { item }))
}

/// The same for one who guards a post from afar, with the sniper rifle and a revolver, and for one who guards it from close by, with a
/// shotgun and a revolver.
pub fn marksman_hotbar() -> [ItemSlot; HOTBAR_SLOTS] {
    hotbar_of(BOT_LOADOUT.map(|item| if item == shared::items::ITEM_AK5 { shared::items::ITEM_REVOLVER } else { item }))
}

pub fn shotgun_hotbar() -> [ItemSlot; HOTBAR_SLOTS] {
    hotbar_of(BOT_LOADOUT.map(|item| match item {
        shared::items::ITEM_AK5 => shared::items::ITEM_SHOTGUN,
        shared::items::ITEM_SNIPER => shared::items::ITEM_REVOLVER,
        other => other,
    }))
}

/// The same for the crew of an ambulance, who are unarmed.
pub fn medic_hotbar() -> [ItemSlot; HOTBAR_SLOTS] {
    let mut items = [0; HOTBAR_SLOTS];
    items[0] = shared::items::ITEM_BANDAGE;
    hotbar_of(items)
}

/// A soldier, a connected player's or a bot's: a component on the player's entity. Passes over players
/// go by `Entities::ids::<With<Player>>()`, in id order as the map they were kept in gave them.
#[derive(crate::entities::Component)]
pub struct Player {
    pub character: Character,
    /// The headlamp is on.
    pub lamp: bool,
    /// `BUTTON_LAMP` was down last tick: holding it switches the lamp once.
    pub lamp_held: bool,
    /// `BUTTON_SKIS` was down last tick: holding it switches the skis once.
    pub ski_held: bool,
    /// The player is an ape for good (APE.md): on dry ground it moves by its hands, and wherever it
    /// is, it is seen as one. Under a canopy, swimming and as a ghost it moves as a soldier does.
    pub ape: bool,
    /// Hands up: a bot that has given in.
    pub surrendered: bool,
    /// Air left, ticks out of `BREATH_FULL` (`mechanics::breath`).
    pub breath: u16,
    /// Ticks spent out of air under the water, for the drowning's pace (`DROWN_EVERY`).
    pub drowning: u16,
    /// While seated the soldier is hidden and rides with the vehicle; input drives the seat.
    pub seat: Option<Seat>,
    /// Riding a ski lift's chair (`mechanics::lifts`): carried, not walking, but out in the world.
    pub lift: Option<LiftRide>,
    /// Held in a Titan's fist (`mechanics::titans`): carried, not walking, but out in the world.
    pub held: Option<Fist>,
    /// Gripped by an ape's hands (`mechanics::tearing`): hung from them, not walking, but out in the world.
    pub gripped: Option<Grip>,
    /// Where they want the fists of the Titan they pilot, as last sent, and how many ticks ago.
    pub fists: Option<ClientHands>,
    pub fists_age: u32,
    /// Where they hold their gun in their own hands, as last sent, and how many ticks ago
    /// (`mechanics::combat`): a player in a headset. `None` for one who aims by their look.
    pub barrel: Option<ClientAim>,
    pub barrel_age: u32,
    /// Ticks until a car can hit this player again.
    pub hit_cooldown: u32,
    /// The input applied this tick; a bot's, until its mind has written that, the last tick's.
    pub input: InputFrame,
    pub inputs: JitterBuffer,
    /// Newest client input sequence already applied, echoed in snapshots for reconciliation.
    pub ack: u32,
    /// What they carry and what they are doing with it.
    pub hands: Hands,
    pub score: Tally,
    /// Shown to everyone in place of the id.
    pub name: String,
    /// Outfit colour, below `PLAYER_COLOR_COUNT`.
    pub color: u8,
    /// The player's own spawn points `[x, z]`, centimetres, all usable when they joined. Empty means
    /// a random one of the world's.
    pub spawns: Vec<[i32; 2]>,
    /// Which of `spawns` the next spawn uses; counts up forever and wraps by `spawns.len()`.
    pub next_spawn: usize,
    /// `TEAM_NONE` for people, who are all against all. Players on the same other team never hurt
    /// each other.
    pub team: u8,
}

/// What a soldier carries, and how far along they are with using it.
#[derive(Clone, Copy, Debug)]
pub struct Hands {
    /// What is in each hotbar slot: `[item, count, ammo]`.
    pub hotbar: [ItemSlot; HOTBAR_SLOTS],
    /// What it holds at the start of every life: its player's choice, or a scenario squad's.
    pub loadout: [ItemSlot; HOTBAR_SLOTS],
    /// The slot in hand, as of the last tick.
    pub selected: Option<usize>,
    /// Ticks until the item in hand can be used again.
    pub fire_cooldown: u32,
    /// Ticks until the next FPV drone is there, in a battle: it runs once the last one is gone.
    pub drone_back: u32,
    /// Ticks left of a reload, or of a bandage being applied (`channel_left`). Zero when idle.
    pub reload_left: u32,
    pub channel_left: u32,
    /// Whether fire was held last tick, so a semi-automatic gun needs a fresh press.
    pub trigger_held: bool,
    /// A golf club's swing meter, stepped by each new input frame (the last one's `seq`).
    pub golf: shared::golf::Meter,
    pub golf_seen: u32,
}

/// What a player has done, for the scoreboard.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tally {
    pub kills: u16,
    pub deaths: u16,
    /// Seconds carrying the backpack, in all (`mechanics::backpack`).
    pub held: u16,
    /// What they have been paid for deliveries, in all (`mechanics::deliveries`).
    pub cash: u32,
}

/// Every player for themselves.
pub const TEAM_NONE: u8 = 0;
/// The team bots are on unless placed on another.
pub const TEAM_BOTS: u8 = 1;
/// Bots a room holds, on top of the `MAX_PLAYERS` people: bots never take a person's place.
pub const MAX_BOTS: usize = 288;
/// How good a shot a bot is unless placed with another skill: 0 is a raw recruit, 1 a marksman.
pub const DEFAULT_SKILL: f32 = 0.5;

/// What a bot is up to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BotMode {
    /// Walking its route.
    Patrol,
    /// Running at someone it has seen, or at where it last saw them.
    Pursue,
    /// Lost them: looking round where they were last seen.
    Search,
    /// Shaken, or out of rounds: getting out of sight, and staying there a while.
    Cover,
    /// Given in: hands up, waiting to see what happens.
    Surrender,
    /// Lying still, waiting for someone to come close.
    PlayDead,
    /// Getting away from what it cannot fight, or broken with nowhere to hide (`bots::evade`).
    Evade,
}

impl BotMode {
    /// Whether it is set on this, and neither what it hears nor whom it sees changes that.
    pub fn committed(self) -> bool {
        matches!(self, Self::Cover | Self::Surrender | Self::PlayDead | Self::Evade)
    }
}

/// What a bot does in a fight shared with others (see `bots::tokens`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Holds a token, or needs none: fights to kill.
    Attacker,
    /// Running round to the target's side.
    Flanker,
    /// In sight of the target with no token: stays put and fires wide.
    Suppressor,
    /// Out of sight with no token: waits a way off for a place to open.
    Holder,
}

/// What kind of soldier a bot is, each from 0 to 1. Skill says how well it shoots; this says what
/// it does about being shot at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Temper {
    /// How much it takes before it breaks. At 1 it never does.
    pub courage: f32,
    /// How close it comes before it stops to fight.
    pub aggression: f32,
    /// How readily it crouches, lies down and takes cover to reload, and how long it stays there.
    pub patience: f32,
}

/// One bot in this many has no fear at all.
const FANATIC_ONE_IN: f32 = 16.0;

impl Temper {
    /// Middling in every way.
    pub const EVEN: Self = Self { courage: 0.5, aggression: 0.5, patience: 0.5 };

    /// A temper of its own, each trait from `draw`, a random number in 0..1.
    pub fn rolled(mut draw: impl FnMut() -> f32) -> Self {
        let courage = if draw() < 1.0 / FANATIC_ONE_IN { 1.0 } else { draw() * 0.9 };
        Self { courage, aggression: draw(), patience: draw() }
    }
}

/// The mind of a bot. Its body is the `Player` with the same id; `Bots` writes that player's input
/// each tick, so it walks, rides and dies exactly as a person does.
#[derive(crate::entities::Component, Clone, Debug, PartialEq)]
pub struct Bot {
    pub home: [f32; 2],
    /// Waypoints `[x, z]`, walked round in order.
    pub route: Vec<[f32; 2]>,
    /// The waypoint it is walking to.
    pub next: usize,
    pub mode: BotMode,
    /// Ticks left of a search.
    pub mode_left: u32,
    /// Facing and looking up or down, radians, turned smoothly rather than snapped.
    pub yaw: f32,
    pub pitch: f32,
    /// Whom it is after and what it knows of them.
    pub sight: Sight,
    /// How it finds its way there.
    pub walk: Walk,
    /// How well it shoots, and how its aim is coming along.
    pub aim: Aim,
    /// The hotbar slot it holds.
    pub slot: u8,
    /// Which way it sidesteps while it stands and fights (-1, 0 or 1), for how many more ticks, and
    /// which way it stepped last.
    pub strafe: i8,
    pub strafe_left: u32,
    pub strafe_last: i8,
    /// Where the last hit it took came from (the attacker, or a blast's centre), until it has
    /// turned that way.
    pub hit_from: Option<[f32; 3]>,
    /// Under orders in a battle: it goes down its route once, without dawdling, and stays at its end.
    pub march: bool,
    /// Told to stay where they are until something happens: whether they rest while they do.
    pub rest: Rest,
    /// Under orders at the wheel: how to go down the route.
    pub drill: Drill,
    /// Under orders on foot: the squad it fights in.
    pub squad: Option<Squad>,
    /// At the stick of a plane: whom it is after, and for how long yet.
    pub sortie: crate::mechanics::Sortie,
    /// Based at an airfield with an aircraft: what they are to do with it, and how far they have come.
    pub mission: Option<crate::mechanics::Mission>,
    /// At the stick of a helicopter: where to, and what it is doing.
    pub flight: crate::mechanics::Flight,
    /// A place of the enemy's that a mortar's gunner drops bombs on and a drone operator sends drones to whether or not anyone of their side
    /// sees somebody there: its middle and how wide it is, metres.
    pub fires_on: Option<([f32; 2], f32)>,
    /// A drone operator's own mind, for one of those in a battle.
    pub operator: Option<crate::mechanics::Operator>,
    /// The vehicle it crews and its seat there, when it is one of a crew.
    pub crew: Option<Crew>,
    /// Alone at the wheel, whether it has stopped and works the gun from there.
    pub at_gun: bool,
    /// The last sound it stopped for and turned to: where that seemed to come from, and the tick.
    pub turned_to: Option<([f32; 3], u32)>,
    /// Of the crew of an ambulance: unarmed, it looks for no fight, and no bot fires at it.
    pub medic: bool,
    /// An ambulance is out to fetch it: it stays where it is.
    pub waits: bool,
    /// What kind of soldier it is.
    pub temper: Temper,
    /// How steady it is, 1 calm to 0 shaken (see `bots::nerve`).
    pub nerve: f32,
    /// The stance it fights in (`BUTTON_CROUCH`, `BUTTON_PRONE` or 0), and ticks until it thinks again.
    pub pose: u32,
    pub pose_left: u32,
    /// The point it is taking cover at, and ticks until it may look for cover again.
    pub cover: Option<[f32; 3]>,
    pub cover_wait: u32,
    /// What it does in a shared fight, and ticks left on its token.
    pub role: Role,
    pub token_left: u32,
    /// The point it is flanking to and ticks left to get there, and whether it has got there and
    /// is next in line for a token.
    pub flank: Option<[f32; 3]>,
    pub flank_left: u32,
    pub flanked: bool,
    /// Ticks left of stopping to look about at a waypoint, and its walking pace there, an axis value.
    pub pause_left: u32,
    pub pace: i8,
    /// Ticks left of getting out of the way of a vehicle, and the heading it runs on meanwhile.
    pub dodge: u32,
    pub dodge_yaw: f32,
    /// Advancing on someone in bounds: ticks left of this bound, and whether it is running in it (or
    /// down and firing). Keeping away from a tank (`BotMode::Evade`): ticks left of this spell, and
    /// whether it is one of firing on it (or of waiting).
    pub bound: u32,
    pub bounding: bool,
    /// A spot to the side it is moving to before it fires again, and ticks before it next moves.
    pub shift: Option<[f32; 3]>,
    pub shift_wait: u32,
    /// Driving: the side it last steered round something on (`steering::avoid`), and what it last felt ahead.
    pub lean: f32,
    pub felt: Option<crate::mechanics::Felt>,
    /// Ticks the vehicle it drives has stood still.
    pub stood: u32,
    /// At the gun of a vehicle with smoke: the smoke it is to throw.
    pub screen: Option<crate::mechanics::Screen>,
    /// Its hand grenades, and anyone else's it has to get away from.
    pub toss: crate::mechanics::Toss,
}

/// How a soldier told to stay where they are takes it (`bots::rest`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rest {
    /// They are not told to.
    #[default]
    Never,
    /// On their guard, until this tick at the least.
    Awake(u32),
    /// At rest: they neither think nor move.
    Resting,
}

/// What a soldier in a battle knows of their squad.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Squad {
    /// Which squad it is: no other in the battle has the same.
    pub id: u32,
    /// Which half of it they are in, 0 or 1: one runs while the other fires.
    pub half: u32,
    /// The heading it looks along once it is in place, radians.
    pub facing: f32,
    /// Whether they are ahead of the others on the way, and walk for those to catch up.
    pub eases: bool,
}

/// What someone a bot sees is to it: a soldier, someone in a vehicle a rifle can reach (through its
/// glass or over its sides), or someone in armour a rifle cannot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Threat {
    #[default]
    Infantry,
    Soft,
    Armour,
}

/// What a bot knows of whom it is after.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sight {
    /// Whom it is after, where they were last seen (the body's centre) and on which tick, and how
    /// fast they seemed to be going then, m/s.
    pub target: Option<u32>,
    pub last_seen: [f32; 3],
    pub seen_tick: u32,
    pub velocity: [f32; 3],
    /// Whether the target was in sight at the last look.
    pub sees: bool,
    /// How far it has taken in whoever is in view, 0 to 1: at 1 it has seen them (see `bots::senses`).
    pub aware: f32,
    /// The person's vehicle a gunner in a battle is taking in, and how far it has, 0 to 1 (`battle::favour`).
    pub noticing: Option<(u32, f32)>,
    /// What they are to it, the vehicle they were in when last seen, and the point of them it aims
    /// at: a soldier's centre, a rider's head, or an armoured hull's middle.
    pub threat: Threat,
    pub vehicle: Option<u32>,
    pub mark: [f32; 3],
}

/// How a bot finds its way.
#[derive(Clone, Debug, PartialEq)]
pub struct Walk {
    /// The nearest it has been to the next corner of its path since it last got closer, and ticks
    /// since then.
    pub best: f32,
    pub stalled: u32,
    /// The corners `[x, z]` still to walk to on its way to `path_to`, the next first, and ticks
    /// until it looks for a better way.
    pub path: Vec<[f32; 2]>,
    pub path_to: [f32; 2],
    pub replan_in: u32,
    /// Whether none was found, so that it heads straight there.
    pub no_way: bool,
    /// Where it last got stuck, which it finds its way round until this tick.
    pub shuns: Option<([f32; 2], u32)>,
    /// Where it was last in the open, as far as is known, and, indoors, where it was first after that: the way it came in by.
    pub came_in: (Option<[f32; 2]>, Option<[f32; 2]>),
    /// Where it has been held for so many ticks of walking, however its way has changed meanwhile.
    pub held: ([f32; 2], u32),
    /// A spot it has not got away from, and for how many ticks it has walked meanwhile.
    pub about: ([f32; 2], u32),
    /// A driver getting out of where it is stuck: its search for how to turn about; the moves it does that by, the next first, and whether something is in
    /// the way of that; or ticks left of backing straight out; and how often it has tried on the way to this goal.
    pub turning: Option<Box<crate::mechanics::Turning>>,
    pub moves: Vec<crate::mechanics::Move>,
    pub blocked: bool,
    pub reverse_left: u32,
    pub tries: u32,
    /// Whether it looks for a way round once it is out, and how many of the points it could go on from it has found none to.
    pub seeks: Option<usize>,
}

impl Walk {
    /// Nowhere to go yet.
    pub fn new() -> Self {
        Walk { best: f32::MAX, stalled: 0, path: Vec::new(), path_to: [0.0; 2], replan_in: 0, no_way: false, shuns: None, came_in: (None, None), held: ([f32::MAX; 2], 0), about: ([f32::MAX; 2], 0), turning: None, moves: Vec::new(), blocked: false, reverse_left: 0, tries: 0, seeks: None }
    }

    /// A driver who is backing, or about to.
    pub fn backs(&self) -> bool {
        self.reverse_left > 0 || self.moves.first().is_some_and(|made| made.back)
    }
}

impl Default for Walk {
    fn default() -> Self {
        Self::new()
    }
}

/// How a driver in a platoon goes down its route (GAME-MODES.md#how-the-armies-fight).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drill {
    /// It stands where it is.
    pub halt: bool,
    /// The vehicle it keeps behind in the column.
    pub behind: Option<u32>,
    /// It goes slowly, for those behind to catch up.
    pub slow: bool,
}

impl Drill {
    /// Waiting to set out.
    pub const STAY: Drill = Drill { halt: true, behind: None, slow: false };
}

/// How a bot shoots.
#[derive(Clone, Debug, PartialEq)]
pub struct Aim {
    /// How good a shot it is, 0 to 1: how quickly it reacts, how close its aim is, how well it leads.
    pub skill: f32,
    /// Ticks before it may fire on someone it has just seen.
    pub react: u32,
    /// Ticks it has had its target in sight, unbroken: its aim settles as this grows.
    pub tracked: u32,
    /// How far off its aim is, yaw and pitch, radians: drawn afresh at every look.
    pub error: [f32; 2],
    /// Which way its first rounds go wide, yaw and pitch, before they walk onto the target.
    pub side: [f32; 2],
    /// Ticks left of holding the trigger down, then of letting it go, for a gun that fires in bursts.
    pub burst: u32,
    pub pause: u32,
    /// Bursts, or shells, a vehicle's gunner in a battle has fired at its target since it came in sight: the
    /// first go wide of someone on foot.
    pub walked: u32,
}

/// A bot's place in a crew: its vehicle, and the seat it works (0 drives, 1 is the gun).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Crew {
    pub vehicle: u32,
    pub seat: usize,
}

impl Bot {
    /// It has its post, the end of its way, `beside` where it was from now on, if it stands there: a vehicle has been parked on it.
    pub fn moves_over(&mut self, beside: [f32; 2]) {
        const THERE: f32 = 5.0;
        if self.march
            && self.next + 1 >= self.route.len()
            && let Some(post) = self.route.last_mut().filter(|post| (post[0] - beside[0]).hypot(post[1] - beside[1]) < THERE)
        {
            *post = beside;
        }
    }

    pub fn new(home: [f32; 2], route: Vec<[f32; 2]>) -> Self {
        Self {
            home,
            route,
            next: 0,
            mode: BotMode::Patrol,
            mode_left: 0,
            yaw: 0.0,
            pitch: 0.0,
            sight: Sight::default(),
            walk: Walk::new(),
            aim: Aim { skill: DEFAULT_SKILL, react: 0, tracked: 0, error: [0.0; 2], side: [0.0; 2], burst: 0, pause: 0, walked: 0 },
            slot: 0,
            strafe: 0,
            strafe_left: 0,
            strafe_last: 0,
            hit_from: None,
            march: false,
            rest: Rest::Never,
            drill: Drill::default(),
            squad: None,
            sortie: Default::default(),
            mission: None,
            flight: Default::default(),
            fires_on: None,
            operator: None,
            crew: None,
            at_gun: false,
            turned_to: None,
            medic: false,
            waits: false,
            temper: Temper::EVEN,
            nerve: 1.0,
            pose: 0,
            pose_left: 0,
            cover: None,
            cover_wait: 0,
            role: Role::Attacker,
            token_left: 0,
            flank: None,
            flank_left: 0,
            flanked: false,
            pause_left: 0,
            pace: 127,
            dodge: 0,
            dodge_yaw: 0.0,
            bound: 0,
            bounding: false,
            shift: None,
            shift_wait: 0,
            lean: 0.0,
            felt: None,
            stood: 0,
            screen: None,
            toss: Default::default(),
        }
    }
}

/// Where a hit on a standing soldier is shown: their chest, this far above the capsule's centre.
const CHEST_Y: f32 = 0.9;

/// What a player's entity carries besides the `Player` to live and die by: full health, coming back
/// `RESPAWN_TICKS` after dying, and a body to hit (their capsule, with the head at the top) with a
/// trail of where it was.
pub fn soldier_life() -> impl crate::entities::Bundle {
    use crate::entities::{Health, Hurtbox, Respawn, Trail};
    let body = Hurtbox { centre_y: 0.0, half_height: CAPSULE_HALF_HEIGHT, radius: HURT_RADIUS, head: Some(HEAD_ZONE_Y), mark_y: CHEST_Y, hit_kind: HIT_BODY };
    (Health::full(PLAYER_MAX_HP), Respawn { delay: RESPAWN_TICKS, left: 0 }, body, Trail::default())
}

impl Player {
    /// A soldier who has just joined, at the origin with nothing asked of them yet.
    pub fn new(name: String, color: u8, team: u8, spawns: Vec<[i32; 2]>, loadout: [ItemSlot; HOTBAR_SLOTS]) -> Self {
        Player {
            character: Character::default(),
            seat: None,
            lift: None,
            held: None,
            gripped: None,
            fists: None,
            fists_age: 0,
            barrel: None,
            barrel_age: 0,
            hit_cooldown: 0,
            input: InputFrame::default(),
            inputs: JitterBuffer::default(),
            ack: 0,
            lamp: false,
            lamp_held: false,
            ski_held: false,
            ape: false,
            surrendered: false,
            breath: BREATH_FULL,
            drowning: 0,
            hands: Hands { hotbar: loadout, loadout, selected: Some(0), fire_cooldown: 0, drone_back: 0, reload_left: 0, channel_left: 0, trigger_held: false, golf: Default::default(), golf_seen: 0 },
            score: Tally::default(),
            name,
            color,
            spawns,
            next_spawn: 0,
            team,
        }
    }

    /// Whether the soldier is out in the world, to be seen, hit and blasted: on foot, or standing
    /// still while flying a drone.
    pub fn embodied(&self) -> bool {
        self.seat.is_none_or(|seat| seat.remote && seat.from.is_none())
    }

    /// The slot in hand.
    pub fn held(&self) -> ItemSlot {
        self.hands.selected.map_or(ItemSlot::default(), |slot| self.hands.hotbar[slot])
    }

    /// Whether the soldier is down in a crouch, kneeling over a drone's controls or sitting on a ski
    /// lift's chair included: not lying down, hanging under a canopy or swimming.
    pub fn crouched(&self) -> bool {
        let c = &self.character;
        (self.input.buttons() & BUTTON_CROUCH != 0 || self.seat.is_some() || self.lift.is_some()) && c.ape.is_none() && !c.prone && !c.chute && !c.swimming && c.down == 0
    }

    /// How the soldier holds themself, for a round to meet.
    pub fn posture(&self) -> crate::entities::Posture {
        use crate::entities::Posture;
        let c = &self.character;
        match (c.prone, c.lying()) {
            (true, _) => Posture::Lying { yaw: c.yaw },
            (false, true) => Posture::Down { yaw: c.yaw },
            _ if self.crouched() && self.kneels() => Posture::Kneeling,
            _ if self.crouched() => Posture::Crouched,
            _ => Posture::Upright,
        }
    }

    /// Whether a crouch has the soldier down on one knee, as they are drawn once they are still. A drone's pilot kneels
    /// wherever they steer it; someone on skis tucks, and on a ski lift they sit.
    fn kneels(&self) -> bool {
        let c = &self.character;
        let still = self.input.forward == 0 && self.input.strafe == 0 && c.knock[0].hypot(c.knock[1]) < STILL_SPEED;
        self.seat.is_some() || (still && c.grounded && !c.skis && self.lift.is_none())
    }

    /// Where the soldier's eye is, for the stance they are in.
    pub fn eye(&self) -> [f32; 3] {
        // A swimmer's crouch takes them down, not their head.
        self.eye_holding(if self.character.swimming { 0 } else { self.input.buttons() })
    }

    /// Where it is when they do not crouch: over what they kneel behind.
    pub fn eye_risen(&self) -> [f32; 3] {
        self.eye_holding(0)
    }

    fn eye_holding(&self, buttons: u32) -> [f32; 3] {
        let c = &self.character;
        // An ape's eyes are nearer the middle of its shorter capsule, and it neither crouches nor lies down.
        let [x, y, z] = if c.ape.is_some() { [0.0, APE_EYE_HEIGHT, 0.0] } else { eye_offset(buttons, c.prone, c.yaw) };
        [c.position[0] + x, c.position[1] + y, c.position[2] + z]
    }

    /// The player looks in first person (`BUTTON_FIRST_PERSON`): their camera is their eye.
    pub fn first_person(&self) -> bool {
        self.input.buttons() & BUTTON_FIRST_PERSON != 0
    }

    /// The point the over-the-shoulder camera turns about on foot, which the crosshair's ray starts from.
    pub fn pivot(&self) -> [f32; 3] {
        let (sin, cos) = from_mrad(self.input.yaw).sin_cos();
        let at = self.character.position;
        [at[0] + cos * ON_FOOT_SHOULDER, at[1] + ON_FOOT_HEIGHT, at[2] - sin * ON_FOOT_SHOULDER]
    }

    /// Takes away anything half done: a reload, a bandage or a golf swing.
    pub fn interrupt(&mut self) {
        self.hands.reload_left = 0;
        self.hands.channel_left = 0;
        self.hands.golf = Default::default();
    }
}

/// Game-side state of a vehicle, an entity's component. Its rigid body lives in `Physics`, under the
/// same id.
#[derive(crate::entities::Component)]
pub struct Vehicle {
    pub kind: u8,
    pub controls: CarControls,
    /// Where it respawns after falling out of the world.
    pub home: ([f32; 3], f32),
    /// Consecutive ticks spent on its side or roof and not moving.
    pub stuck_ticks: u32,
    /// What a tank's turret has left before it comes off (`TANK_TURRET_HP` when whole).
    pub turret_hp: u8,
    /// Crash damage as the snapshot carries it (`DAMAGE_*`); all zeros when unhurt. An armoured
    /// vehicle's parts are in it too (`DAMAGE_PARTS`, kept by `armor::sync_parts`).
    pub damage: [u8; shared::protocol::DAMAGE_SLOTS],
    /// What each of an armoured vehicle's parts has left (`shared::armor::Part::slot`); full when whole.
    pub parts: [u8; PARTS],
    /// Ticks before it may throw sparks again.
    pub scrape_in: u8,
    /// Its lamps are on: switched by its driver's `BUTTON_LAMP`, and out once nobody drives it or it is wrecked.
    pub lamp: bool,
    /// The driver's `BUTTON_LAMP` was down last tick: holding it switches the lamps once.
    pub lamp_held: bool,
    /// Its siren sounds and the beacons of its light bar flash (`FLAG_SIREN`): a police car's or an
    /// ambulance's on a call, or one a player drives and switched on with `BUTTON_SIREN`. Off until
    /// whoever sends it on a call, or drives it, switches it on.
    pub siren: bool,
    /// The driver's `BUTTON_SIREN` was down last tick: holding it switches the siren once.
    pub siren_held: bool,
    /// Its doors (`VehicleDef::doors`): what each has taken, which stand open, and which have come off.
    pub doors: DoorState,
}

/// What a vehicle's doors are doing, by the index of each in `VehicleDef::doors` (VEHICLES.md#doors).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DoorState {
    /// The damage each door has taken; it comes off at its `DoorDef::hp`.
    pub damage: [f32; MAX_DOORS],
    /// Bit `n` is set while door `n` is unlatched: open, swinging, or being pulled shut.
    pub open: u8,
    /// Bit `n` is set once door `n` has come off.
    pub gone: u8,
    /// Ticks until each open door is pulled shut, 0 for one that stays as it is.
    pub shut_in: [u16; MAX_DOORS],
    /// Bit `n` is set while someone pulls door `n` shut; it latches once it gets there.
    pub pulling: u8,
    /// How far each door stands open, radians, from 0 shut to its `DoorDef::swing`.
    pub angle: [f32; MAX_DOORS],
    /// How fast each door swings on its hinge, radians a second, + opening.
    pub rate: [f32; MAX_DOORS],
    /// Where the outer edge of each open door was last tick in the world, metres, for the path it
    /// swept since to be checked for what it snagged on. `None` for a shut door.
    pub tip: [Option<[f32; 3]>; MAX_DOORS],
    /// The car's velocity last tick, m/s, for how hard it speeds up, brakes or turns.
    pub velocity: [f32; 3],
}

impl DoorState {
    /// Whether door `n` is off.
    pub fn off(&self, n: usize) -> bool {
        self.gone & (1 << n) != 0
    }

    /// Whether door `n` stands open.
    pub fn ajar(&self, n: usize) -> bool {
        self.open & (1 << n) != 0
    }

    /// How far door `n` stands open as a share of `swing`, for the wire: 0 shut, 255 wide open.
    pub fn share(&self, n: usize, swing: f32) -> u8 {
        if self.off(n) { 0 } else { (self.angle[n] / swing * 255.0).round().clamp(0.0, 255.0) as u8 }
    }
}

impl Vehicle {
    /// What each part of a fresh `kind` has.
    pub fn fresh_parts(kind: u8) -> [u8; PARTS] {
        let armor = &shared::vehicles::vehicle_def(kind).armor;
        std::array::from_fn(|slot| armor.module(slot).map_or(0, |module| module.hp))
    }

    /// Put back as new: no damage, its turret on and every part whole.
    pub fn renew(&mut self) {
        self.damage = [0; shared::protocol::DAMAGE_SLOTS];
        self.turret_hp = shared::consts::TANK_TURRET_HP;
        self.parts = Vehicle::fresh_parts(self.kind);
        self.doors = DoorState::default();
    }
}

/// What a vehicle with nobody at its wheel is driven by: the controls `mechanics::Traffic` asks of a
/// car of the traffic that is off its rails. A component on the vehicle's entity.
#[derive(crate::entities::Component, Clone, Copy, Debug)]
pub struct Autopilot(pub CarControls);

/// A vehicle whose fuel is alight: it loses health until it is a wreck. `ticks` counts how long it has
/// burnt.
#[derive(crate::entities::Component, Clone, Copy, Debug, PartialEq)]
pub struct Burning {
    pub ticks: u32,
}

/// What a drone carries beyond being a vehicle: a component on the vehicle's entity. The `Drones`
/// mechanic owns it.
#[derive(crate::entities::Component, Clone, Copy, Debug, PartialEq)]
pub struct Drone {
    /// `KIND_DRONE` or `KIND_LOITER`, which picks its `shared::vehicles::drone_def`.
    pub kind: u8,
    /// Who launched it, credited with what it blows up.
    pub owner: u32,
    /// Ticks of flight left in the battery.
    pub energy: u32,
    /// Its owner is flying it. Once the link is lost it falls, and goes off on whatever it lands on.
    pub linked: bool,
    /// The owner's health at launch: losing any of it breaks their concentration, and the link.
    pub pilot_hp: u8,
    /// Ticks a falling drone has left before it goes off by itself.
    pub fall_left: u32,
}

/// Who rides it: the player in each of its seats, as many as it has, seat 0 the driver's. A component
/// on a vehicle's entity; the `Vehicles` mechanic seats and unseats. Indexing it past the last seat
/// panics, so code that does not know how many there are asks `rider`.
#[derive(crate::entities::Component, Clone, Debug, PartialEq, Eq)]
pub struct Seats(Vec<Option<u32>>);

impl Seats {
    /// `count` seats, all free.
    pub fn empty(count: usize) -> Self {
        Seats(vec![None; count])
    }

    /// Who sits in seat `index`; nobody past the last seat.
    pub fn rider(&self, index: usize) -> Option<u32> {
        self.0.get(index).copied().flatten()
    }

    /// Everyone aboard, in seat order.
    pub fn riders(&self) -> impl Iterator<Item = u32> + '_ {
        self.0.iter().flatten().copied()
    }

    pub fn vacant(&self) -> bool {
        self.0.iter().all(Option::is_none)
    }

    /// The first free seat.
    pub fn free(&self) -> Option<usize> {
        self.0.iter().position(Option::is_none)
    }

    /// The first free seat from `index` on.
    pub fn free_from(&self, index: usize) -> Option<usize> {
        (index..self.0.len()).find(|&seat| self.0[seat].is_none())
    }

    /// Empties seat `index`, returning who sat there.
    pub fn take(&mut self, index: usize) -> Option<u32> {
        self.0.get_mut(index).and_then(Option::take)
    }

    /// Empties every seat, returning who sat in them.
    pub fn take_all(&mut self) -> Vec<u32> {
        self.0.iter_mut().filter_map(Option::take).collect()
    }
}

impl std::ops::Deref for Seats {
    type Target = [Option<u32>];
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for Seats {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// A vehicle at zero `Health` is a wreck: it burns where it lies for `left` more ticks, then the room
/// puts a fresh one back at its `home`. The `Vehicles` mechanic owns it.
#[derive(crate::entities::Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wreck {
    pub left: u32,
}

/// A vehicle at zero `Health` that has not gone up yet: it has burnt for `ticks` while its crew gets out,
/// and is a `Wreck` once it has burnt `DOOM_TICKS` (and, on legs, has come down). `away` is the way (x, z,
/// a unit vector) the blow that finished it was going, which a wreck on legs falls along. The `Vehicles`
/// mechanic owns it.
#[derive(crate::entities::Component, Clone, Copy, Debug, PartialEq)]
pub struct Doomed {
    pub ticks: u32,
    pub away: [f32; 2],
}

/// What a weapon mount (`shared::mounts::MountDef`) is doing: where it points, when it can fire
/// again and what it has left. The `Gunnery` mechanic owns it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mount {
    /// Yaw relative to the hull, radians, + turns left.
    pub yaw: f32,
    /// Elevation, radians, + is up.
    pub pitch: f32,
    /// Ticks until the next round.
    pub cooldown: u32,
    /// Rounds fired so far, modulo 256: which barrel of several is next, and how the client knows to
    /// draw one.
    pub shots: u8,
    /// A mortar's range dial, metres; 0 until it is first dialled.
    pub range: f32,
    /// A machine gun's heat, 0..=255: at 255 it jams until it has cooled to `GUN_UNJAM`.
    pub heat: f32,
    pub jammed: bool,
    /// Rounds left, for a mount that can run out.
    pub ammo: u8,
    /// Ticks towards more ammo (`shared::mounts::Refill`).
    pub refill: u32,
    /// A gun with two kinds of round has its second (`Fire::Shell::alt`) loaded.
    pub alt: bool,
    /// `BUTTON_AMMO` was down last tick: holding it swaps the round once.
    pub swapping: bool,
    /// A beam's ticks charged so far, and its ticks of burning left (`Fire::Beam`).
    pub charge: u32,
    pub beam: u32,
    /// How far along the reticle's line the gun is laid, metres: what the reticle is on, eased towards
    /// (`MOUNT_AIM_EASE`) so the barrel glides rather than jumps. 0 until first laid.
    pub reach: f32,
}

impl Mount {
    /// A mount of `def` as a fresh vehicle has it.
    pub fn fresh(def: &MountDef) -> Self {
        // A gun laid about the side starts pointing out of its door, in the middle of its arc.
        let yaw = if let shared::mounts::Aim::Mount { centre, .. } = def.aim { centre } else { 0.0 };
        Mount { yaw, ammo: def.ammo.map_or(0, |ammo| ammo.full), ..Mount::default() }
    }
}

/// A vehicle's weapons: a component on the entities of the vehicles that have any, holding the mounts'
/// definitions (`VehicleDef::mounts` for a kind's own) and what each is doing, in the order they are
/// worked. The `Gunnery` mechanic owns it.
#[derive(crate::entities::Component, Clone, Debug, PartialEq)]
pub struct Mounts {
    pub defs: &'static [MountDef],
    pub state: Vec<Mount>,
}

impl Mounts {
    /// Mounts of `defs` as a fresh vehicle has them; `None` for no mounts at all.
    pub fn fresh(defs: &'static [MountDef]) -> Option<Self> {
        (!defs.is_empty()).then(|| Mounts { defs, state: defs.iter().map(Mount::fresh).collect() })
    }

    /// The mount the snapshot shows as `show`, if there is one.
    pub fn shown(&self, show: Show) -> Option<&Mount> {
        self.defs.iter().zip(&self.state).find(|(def, _)| def.show == show).map(|(_, mount)| mount)
    }

    /// The mount the snapshot shows as the turret.
    pub fn turret(&self) -> Option<&Mount> {
        self.shown(Show::Turret)
    }

    /// Puts the pilot's arms back as a fresh vehicle's: guns cool and racks full. A turret keeps its
    /// aim and its count.
    pub fn restock(&mut self) {
        for (def, mount) in self.defs.iter().zip(&mut self.state) {
            if def.show.arms() {
                *mount = Mount::fresh(def);
            }
        }
    }
}

/// A gun's heat as the wire carries it.
pub(super) fn heat_byte(heat: f32) -> u8 {
    heat.round().clamp(0.0, 255.0) as u8
}

/// A Sentinel's air tank, or a hen's stamina, on the wire: 0..=255 of full (`SCANNER_AIR` and
/// `HEN_STAMINA` are both 1). The client's codec divides it back (`thrust.air`), and `SimMotor`
/// scales that by `SCANNER_AIR` for the prediction.
pub(super) fn air_byte(tank: f32) -> u8 {
    (tank / SCANNER_AIR * 255.0).round().clamp(0.0, 255.0) as u8
}

/// A drone's battery on the wire: 0..=255 of full. Mirrored by the client's drone gauge.
pub(super) fn battery_byte(drone: &Drone) -> u8 {
    (drone.energy as f32 / shared::vehicles::drone_def(drone.kind).energy_ticks as f32 * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Everything mechanics may read and change.
pub struct World {
    pub tick: u32,
    /// How its days go, by that tick.
    pub day: shared::day::Day,
    pub map: WorldFile,
    pub physics: Physics,
    /// The families moved to components so far: players (and bots' minds, a `Bot` on the player's
    /// entity), roosters, items on the ground, projectiles and vehicles, in one id space.
    pub entities: crate::entities::Entities,
    /// Where a soldier can walk, built as the bots look for ways round things.
    pub nav: crate::navigation::NavGrid,
    /// Where an army's vehicles can go across country.
    pub tracks: crate::navigation::NavGrid,
    pub(super) next_id: u32,
    pub rng: Rng,
    /// Rifle shots since the last snapshot, for drawing tracers. Drained when snapshots go out.
    pub shots: Vec<ShotEvent>,
    /// What vehicles' armour made of the rounds that met it this tick, for the shooters and the crews
    /// (`S_ARMOR`). Drained every tick.
    pub armor_hits: Vec<crate::mechanics::ArmorHit>,
    /// Marks rounds left on vehicles' armour since the last snapshot, with where each vehicle was (for
    /// who is near enough to be told). Sent with the snapshots (`S_MARKS`).
    pub marks: Vec<(HullMark, [f32; 3])>,
    /// Bullets fired in the last few ticks, each sent to the clients near it in a couple of snapshots.
    pub bullets: Vec<BulletSpawn>,
    /// What the damage path runs the moment something is hurt or dies, from the mechanics' `hooks`.
    pub hooks: crate::events::Hooks,
    /// Solid trees by identity, to look their size up from a collider hit.
    pub(super) trees_by_id: HashMap<ObjId, usize>,
    /// The pieces of the fences and walls by identity.
    pub(super) lines_by_id: HashMap<ObjId, shared::world::LinePiece>,
    /// The tombstones by identity.
    pub(super) graves_by_id: HashMap<ObjId, usize>,
    /// Buildings by identity.
    pub(super) buildings_by_id: HashMap<ObjId, usize>,
    /// The buildings, and those with glass in them, by place.
    pub built: super::squares::Squares,
    pub glazed: super::squares::Squares,
    /// Health left on buildings and trees that have been hurt but still stand.
    pub object_hp: HashMap<Obj, u16>,
    /// Everything destroyed so far and not yet grown back or mended, oldest first. A joiner is told all of it.
    pub destroyed: Vec<Felled>,
    /// `destroyed`, to ask of: a blast asks it of everything it reaches.
    pub felled: std::collections::HashSet<Obj>,
    /// Buildings that have had cells blasted out of them: how they are cut and what is gone.
    pub carves: HashMap<ObjId, Carving>,
    /// What changed since the last tick, for `Game::step` to tell everyone reliably.
    pub fresh: Fresh,
    /// Carved buildings waiting to have their structure checked (`settle`), by the tick they are due.
    pub strained: HashMap<ObjId, u32>,
    /// Carved buildings whose colliders are out of date: rebuilt once at the end of the tick
    /// (`flush_buildings`) however many cuts they took in it, as the physics only takes a new shape
    /// at the start of its next step anyway.
    pub reshaped: std::collections::BTreeSet<ObjId>,
    /// Cells that have lost their hold and are still falling: where each column of them lands and when.
    pub rubble: Vec<Rubble>,
    /// The craters dug in the last `CRATER_FADE_SECONDS` (at most `CRATER_MAX_KEPT`), oldest first, with
    /// the tick each was dug: their marks, for a joiner (`game/craters.rs`). Their heights stay in `map.ground`.
    pub craters: std::collections::VecDeque<(u32, shared::protocol::CraterEntry)>,
    /// The ground as the importer left it: what `CRATER_MAX_DEPTH` is measured from, and what a joiner's
    /// `Dug` is the difference from. Copied as the world is built, not when the first crater lands: a big
    /// world's is megabytes, and fresh memory is slow to come by on a small virtual server.
    pub pristine: Vec<i32>,
    /// The tiles `(col, row)` whose ground a crater changed and has not healed, with the tick the last
    /// crater changed each.
    pub dug_tiles: std::collections::BTreeMap<(u16, u16), u32>,
    /// The cubes players have placed with bricks (`game/construct.rs`).
    pub construct: shared::construct::Construct,
    /// Chunks of cubes whose colliders are out of date, rebuilt once a tick however many cubes changed.
    pub construct_dirty: std::collections::BTreeSet<shared::construct::Pos>,
    /// The backpack, in a world whose scenario places one (`mechanics::backpack`).
    pub backpack: Option<crate::mechanics::BackpackState>,
    /// The battle and how it stands, in a world whose scenario has one (`battle`).
    pub battle: Option<crate::battle::Battle>,
    /// The delivery board and its jobs, in a world whose scenario has deliveries (`mechanics::deliveries`).
    pub deliveries: Option<crate::mechanics::DeliveryState>,
    /// What `Buses` asks of the room: drivers to add and to take away. Drained every tick.
    pub bus_calls: Vec<crate::mechanics::BusCall>,
    /// What `Traffic` asks of the room: drivers to put on their feet as civilians. Drained every tick.
    pub traffic_calls: Vec<crate::mechanics::TrafficCall>,
    /// How many cars of traffic there are for each kilometre of lane that they drive
    /// (`mechanics::Traffic`); 0 for none.
    pub traffic: f32,
    /// How high above the ground people drop in under their parachutes, metres.
    pub drop_from: f32,
    /// The police cars and ambulances: what is asked of them and where they are (`mechanics::Traffic`
    /// drives them).
    pub fleet: crate::mechanics::Fleet,
    /// What the emergency services ask of the room: their people to put on their feet and to take
    /// away. Drained every tick.
    pub emergency_calls: Vec<crate::mechanics::EmergencyCall>,
    /// Signed-in players' statistics to write down (`mechanics::Statistics`). `Game` sends them to the
    /// writer every tick.
    pub saves: Vec<crate::accounts::Save>,
}

impl World {
    /// Says that `event` happened, for whoever reads that kind (see `crate::events`).
    pub fn send<E: Message>(&mut self, event: E) {
        self.entities.ecs.resource_mut::<Messages<E>>().write(event);
    }

    /// The queue of events of kind `E`, for a reader with its own cursor.
    pub fn events<E: Message>(&self) -> &Messages<E> {
        self.entities.ecs.resource::<Messages<E>>()
    }

    /// The events of kind `E` sent this tick, in the order they were sent.
    pub fn happened<E: Message>(&self) -> impl ExactSizeIterator<Item = &E> {
        self.events::<E>().iter_current_update_messages()
    }

    /// The vehicle player `id` sits in and where their head is in the world, if they sit in it (not
    /// flying it from afar) and its crew show (`shared::vehicles::seat_head`).
    pub fn seated_head(&self, id: u32) -> Option<(u32, [f32; 3])> {
        let seat = self.entities.get::<Player>(id)?.seat.filter(|seat| !seat.remote)?;
        let vehicle = self.entities.get::<Vehicle>(seat.vehicle)?;
        let local = shared::vehicles::seat_head(vehicle.kind, seat.index, self.entities.get::<Mounts>(seat.vehicle).and_then(Mounts::turret).map_or(0.0, |gun| gun.yaw))?;
        Some((seat.vehicle, self.physics.car_pose(seat.vehicle)?.world_point(local)))
    }

    /// The tree `id` names, if it is one that can be hit.
    pub fn tree(&self, id: ObjId) -> Option<&Tree> {
        self.trees_by_id.get(&id).and_then(|&index| self.map.trees.get(index))
    }

    /// The piece of a fence or wall `id` names.
    pub fn line_piece(&self, id: ObjId) -> Option<&shared::world::LinePiece> {
        self.lines_by_id.get(&id)
    }

    /// The tombstone `id` names.
    pub fn grave(&self, id: ObjId) -> Option<&shared::world::Grave> {
        self.graves_by_id.get(&id).and_then(|&index| self.map.graves.get(index))
    }

    /// How badly the standing building `object` is hurt: 0 (not at all) to `DAMAGE_STAGES`.
    pub fn damage_stage(&self, object: Obj) -> Option<u8> {
        let Obj::Building(id) = object else { return None };
        let full = self.building(id)?.hp() as u32;
        let left = self.object_hp.get(&object).copied().map_or(full, u32::from);
        Some(DAMAGE_STAGE_HEALTH.iter().filter(|&&percent| left * 100 <= full * percent).count() as u8)
    }

    /// Takes the cells within `radius` metres of `point` out of standing building `id`, and every
    /// cell that leaves with nothing under it, and swaps its collider for what is left. Returns what
    /// was cut: `None` when it is not a building that can be carved, or the blast broke nothing.
    pub fn carve(&mut self, id: ObjId, point: [f32; 3], radius: f32) -> Option<Cut> {
        let at = point.map(to_cm);
        let carving = self.carving(id)?;
        let cut = carving.shell.blast(&mut carving.removed, at, to_cm(radius));
        self.finish_cut(id, at, cut)
    }

    /// `carve` all along the line from `from` to `to`, metres, as something going through the building at `velocity`
    /// takes it with it: the pieces fly the way it goes.
    pub fn gouge(&mut self, id: ObjId, from: [f32; 3], to: [f32; 3], radius: f32, velocity: [f32; 3]) -> Option<Cut> {
        let carving = self.carving(id)?;
        let cut = carving.shell.gouge(&mut carving.removed, from.map(to_cm), to.map(to_cm), to_cm(radius));
        // Thrown from a little behind the middle of what broke.
        let count = cut.blasted.len().max(1) as i64;
        let sum = cut.blasted.iter().fold([0i64; 3], |sum, &cell| {
            let centre = carving.shell.centre(cell);
            std::array::from_fn(|k| sum[k] + i64::from(centre[k]))
        });
        let speed = shared::vec3::length(velocity).max(1.0);
        let at = std::array::from_fn(|k| (sum[k] / count) as i32 - to_cm(velocity[k] / speed * THROWN_FROM));
        self.finish_cut(id, at, cut)
    }

    /// A round of `damage` hits standing building `id` at `point`: the piece of wall there loses
    /// that much health and breaks out when it has none. As `carve` for what it returns.
    pub fn chip(&mut self, id: ObjId, point: [f32; 3], damage: u8) -> Option<Cut> {
        let at = point.map(to_cm);
        let carving = self.carving(id)?;
        let cut = carving.shell.chip(&mut carving.removed, &mut carving.hp, at, damage);
        self.finish_cut(id, at, cut)
    }

    /// Building `id`'s cells, cut the first time they are asked for.
    pub(super) fn carving(&mut self, id: ObjId) -> Option<&mut Carving> {
        if !self.carves.contains_key(&id) {
            let carving = self.cut_building(id)?;
            self.carves.insert(id, carving);
        }
        self.carves.get_mut(&id)
    }

    /// Swaps the collider and queues the news for a cut that took something.
    fn finish_cut(&mut self, id: ObjId, at: [i32; 3], cut: Cut) -> Option<Cut> {
        if cut.is_empty() {
            return None;
        }
        self.reshaped.insert(id);
        self.fresh.carved.push((id, at, cut.clone()));
        self.drop_rubble(id, &cut.fell);
        self.loosen_beside_cells(id, &cut);
        // Whatever it lost is looked at again in a moment: the first cut sets the time, not each one.
        // Not a bridge: its reinforced concrete is not weighed as a house's walls are (`Shell::strain`),
        // where a hole in a pier's side, its every cell carrying the whole deck, would bring it down.
        // It falls only where a cut leaves it on nothing, too narrow, or cut off (`unsupported_after`).
        if !self.is_bridge(id) {
            self.strained.entry(id).or_insert(self.tick.wrapping_add(STRAIN_DELAY));
        }
        Some(cut)
    }

    /// Starts the cells `fell` of building `id` falling: one `Rubble` for each column of them, landing
    /// when something let go at that height would reach the building's base.
    fn drop_rubble(&mut self, id: ObjId, fell: &[u32]) {
        let (Some(carving), Some(base)) = (self.carves.get(&id), self.building(id).map(|b| b.base as f32 / 100.0)) else { return };
        let mut columns: HashMap<(i32, i32), (f32, u32)> = HashMap::new();
        for &cell in fell {
            let c = carving.shell.centre(cell);
            let column = columns.entry((c[0], c[2])).or_insert((f32::MIN, 0));
            column.0 = column.0.max(c[1] as f32 / 100.0);
            column.1 += 1;
        }
        let mut landing: Vec<Rubble> = columns
            .into_iter()
            .map(|((x, z), (top, cells))| {
                let fall = (top - base).max(0.0);
                let due = self.tick.wrapping_add((((2.0 * fall / 9.8).sqrt()) * shared::consts::TICK_RATE as f32).ceil() as u32 + 1);
                Rubble { due, at: [x as f32 / 100.0, z as f32 / 100.0], top, ground: base, cells }
            })
            .collect();
        landing.sort_unstable_by(|a, b| (a.due, a.at[0].to_bits(), a.at[1].to_bits()).cmp(&(b.due, b.at[0].to_bits(), b.at[1].to_bits())));
        self.rubble.extend(landing);
    }

    /// Checks the structure of the carved buildings that are due, at most `STRAIN_PER_TICK` a tick
    /// and the longest overdue first, so a room full of wrecks spreads the work over ticks. What a
    /// building cannot hold up crumbles (a `Cut` with only `fell`, told like any other), and it is
    /// looked at again after `STRAIN_DELAY`, until nothing more goes.
    pub fn settle(&mut self) {
        let tick = self.tick;
        // Now and then, the faces kept of buildings no longer being cut are let go.
        if tick.is_multiple_of(shared::consts::TICK_RATE) {
            for carving in self.carves.values_mut() {
                if tick.wrapping_sub(carving.cut_at) > KEEP_FACES_TICKS {
                    carving.standing = None;
                }
            }
        }
        let mut due: Vec<(u32, ObjId)> = self.strained.iter().map(|(&id, &at)| (tick.wrapping_sub(at), id)).filter(|&(late, _)| late < u32::MAX / 2).collect();
        due.sort_unstable_by_key(|&(late, id)| (std::cmp::Reverse(late), id));
        for (_, id) in due.into_iter().take(STRAIN_PER_TICK) {
            self.strained.remove(&id);
            let Some(carving) = self.carves.get_mut(&id) else { continue };
            let cut = carving.shell.strain(&mut carving.removed, &carving.whole);
            if cut.is_empty() {
                continue;
            }
            let [x, y, z] = cut.fell.iter().fold([0i64; 3], |sum, &cell| {
                let c = carving.shell.centre(cell);
                [sum[0] + i64::from(c[0]), sum[1] + i64::from(c[1]), sum[2] + i64::from(c[2])]
            });
            let n = cut.fell.len() as i64;
            let at = [(x / n) as i32, (y / n) as i32, (z / n) as i32];
            self.finish_cut(id, at, cut);
        }
    }

    /// Gives every building cut this tick its new collider: what still stands of it.
    pub fn flush_buildings(&mut self) {
        for id in std::mem::take(&mut self.reshaped) {
            let (Some(carving), Some(&index)) = (self.carves.get_mut(&id), self.buildings_by_id.get(&id)) else { continue };
            let standing = sim::building_solid_kept(&self.map, index, (&carving.shell, &carving.removed), &carving.floor, &mut carving.standing);
            carving.cut_at = self.tick;
            self.physics.replace_building(Obj::Building(id), standing);
        }
    }

    /// Opens (`open`) or shuts gate `opening` of building `id` (its number among the building's
    /// openings): a shut gate is wall in the building's collider from the next step, and everyone
    /// is told (`Fresh::gates`). False, and nothing done, when there is no such gate or it is so already.
    pub fn set_gate(&mut self, id: ObjId, opening: u32, open: bool) -> bool {
        let Some(&index) = self.buildings_by_id.get(&id) else { return false };
        {
            let Some(look) = self.map.looks.get_mut(index) else { return false };
            if look.inside.is_empty() || !look.windows.get(opening as usize).is_some_and(|w| w.is_gate()) || look.shut.contains(&opening) != open {
                return false;
            }
            if open {
                look.shut.retain(|&gate| gate != opening);
            } else {
                look.shut.push(opening);
                look.shut.sort_unstable();
            }
        }
        let shape = match self.carves.get_mut(&id) {
            Some(carving) => sim::building_solid_kept(&self.map, index, (&carving.shell, &carving.removed), &carving.floor, &mut carving.standing),
            None => sim::building_shape(&self.map, index),
        };
        self.physics.replace_building(Obj::Building(id), shape);
        self.fresh.gates.push((id, opening, open));
        true
    }

    /// Whether gate `opening` of building `id` stands shut; `None` when there is no such gate.
    pub fn gate_shut(&self, id: ObjId, opening: u32) -> Option<bool> {
        let look = self.map.looks.get(*self.buildings_by_id.get(&id)?)?;
        (!look.inside.is_empty() && look.windows.get(opening as usize).is_some_and(|w| w.is_gate())).then(|| look.shut.contains(&opening))
    }

    /// The gates of the world that stand open: the building and the gate's number among its openings.
    pub fn open_gates(&self) -> Vec<(ObjId, u32)> {
        let mut open = Vec::new();
        for (look, &id) in self.map.looks.iter().zip(&self.map.building_ids) {
            if look.inside.is_empty() {
                continue;
            }
            open.extend(shared::windows::gates(&look.windows).into_iter().filter(|gate| !look.shut.contains(gate)).map(|gate| (id, gate)));
        }
        open
    }

    /// Building `id` cut into cells, as `physics::building_shell`. A bridge's section stands on the
    /// ground under it (`Shell::anchor_to_ground`), and its cells are concrete (`BRIDGE_CELL_HP`).
    pub(super) fn cut_building(&self, id: ObjId) -> Option<Carving> {
        let index = *self.buildings_by_id.get(&id)?;
        let (mut shell, floor) = sim::building_shell(&self.map, index)?;
        let bridge = self.is_bridge(id);
        if bridge {
            // The ground as the importer left it, so a crater dug at a pier's foot does not leave it
            // standing on nothing: the nearest sample is near enough for a tolerance of a cell.
            let ground = &self.map.ground;
            let heights = &self.pristine;
            let last = i64::from(ground.side.max(1)) - 1;
            let at = |v: i32| (((i64::from(v) - i64::from(ground.origin)) as f64 / f64::from(ground.cell.max(1))).round() as i64).clamp(0, last);
            shell.anchor_to_ground(|x, z| if ground.is_flat() { 0 } else { heights.get((at(z) * (last + 1) + at(x)) as usize).copied().unwrap_or(0) });
        }
        let removed = shell.untouched();
        let mut hp = shell.fresh_hp();
        if bridge {
            hp.fill(shared::carve::BRIDGE_CELL_HP);
        }
        let whole = shell.hold(&removed);
        Some(Carving { shell, removed, hp, floor, whole, standing: None, cut_at: self.tick })
    }

    /// Whether building `id` is a section of a bridge (`BUILDING_BRIDGE`).
    pub fn is_bridge(&self, id: ObjId) -> bool {
        self.building(id).is_some_and(|building| building.kind == shared::world::BUILDING_BRIDGE)
    }

    /// The building `id` names.
    pub fn building(&self, id: ObjId) -> Option<&Building> {
        self.buildings_by_id.get(&id).and_then(|&index| self.map.buildings.get(index))
    }

    pub fn alloc_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }
}

/// The news of a tick, drained and broadcast by `Game::step`.
#[derive(Default)]
pub struct Fresh {
    /// What was destroyed, with how violently (0..=255, see `combat::damage_object`).
    pub destroyed: Vec<(Obj, i16, u8)>,
    /// Buildings hurt that need telling about: the damage stage they are in, and where a blast landed if it leaves a mark.
    pub damaged: Vec<FreshDamage>,
    /// Bites taken: the building, where the blast was (centimetres) and the cells it broke and left hanging.
    pub carved: Vec<FreshCarve>,
    /// Craters dug.
    pub craters: Vec<shared::protocol::CraterEntry>,
    /// What happened to the cubes, to go out as one `Built`.
    pub built: FreshBuilt,
    /// Messages for everyone (`NOTICE_SAY`): a golf ball holed.
    pub said: Vec<String>,
    /// Messages for one player each (`NOTICE_SAY`): that the police have arrested them.
    pub told: Vec<(u32, String)>,
    /// Gates opened or shut: the building, the gate's number among its openings, and whether it is open now.
    pub gates: Vec<(ObjId, u32, bool)>,
    /// Vehicles that came out of a fuel station's wash healed (`carwash`), to go out as one `Washed`.
    pub washed: Vec<u32>,
    /// Vehicles bought at a dealer this tick (`dealers`), each to go out as an `Ordered`.
    pub ordered: Vec<shared::protocol::Ordered>,
    /// Vehicles sold to a dealer this tick (`dealers`), each to go out as a `Sold`.
    pub sold: Vec<shared::protocol::Sold>,
}

/// Something of the static world brought down: a tree felled, a piece of fence or wall broken, a building
/// gone. Trees grow back and pieces are mended (DESTRUCTION.md#regrowth).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Felled {
    pub object: Obj,
    /// The way it fell, milliradians (`look`'s convention: 0 faces -Z).
    pub yaw: i16,
    /// The tick it came down.
    pub since: u32,
    /// How far it has grown back (`GROWN_*`): `GROWN_LOG` when it has just come down.
    pub stage: u8,
    /// Whether it stays gone: a tree cleared from an army's base (`World::clear_trees`).
    pub for_good: bool,
}

/// A building hurt: its identity, its damage stage and where a blast marked it.
pub type FreshDamage = (ObjId, u8, Option<[f32; 3]>);

/// A building's cells and which of them are gone. Made the first time a blast reaches it.
pub struct Carving {
    pub shell: Shell,
    /// One flag per cell: taken out, by a blast or by having nothing under it.
    pub removed: Vec<bool>,
    /// Health left in each cell against bullets; a blast does not read it.
    pub hp: Vec<u8>,
    /// The floor's triangles, which are never carved but stay in the building's collider.
    pub floor: Vec<Tri>,
    /// How the building was held up when whole, to measure what is left against (`Shell::strain`).
    pub whole: shared::carve::Hold,
    /// Its faces as they stand, kept between cuts so a cut works out again only those near it
    /// (`sim::building_solid_kept`); made at its first cut, and let go once it has gone
    /// `KEEP_FACES_TICKS` uncut (`settle`), as it is memory a building no longer being shelled does not need.
    pub standing: Option<shared::facade::Standing>,
    /// The tick its collider was last made again.
    pub cut_at: u32,
}

/// Ticks a carved building keeps its faces as they stand (`Carving::standing`) after its last cut: a
/// minute, longer than a tank takes to reload or a fight round a house lulls.
pub const KEEP_FACES_TICKS: u32 = 60 * shared::consts::TICK_RATE;

/// Ticks between a carved building being hurt and its structure being checked: long enough to
/// groan, short enough to be blamed on the blast.
pub const STRAIN_DELAY: u32 = 30;
/// Most buildings whose structure is checked in one tick.
pub const STRAIN_PER_TICK: usize = 2;
/// What something breaks going through a building is thrown from this far behind it, metres (`World::gouge`).
const THROWN_FROM: f32 = 1.5;

/// A column of cells falling from a building: where it comes down (metres), the height of its top and
/// of the ground under it, how many cells are in it, and the tick it lands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rubble {
    pub due: u32,
    pub at: [f32; 2],
    pub top: f32,
    pub ground: f32,
    pub cells: u32,
}

/// Cubes placed (what each is), dug out, shot or blasted, and fallen, since the last tick.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FreshBuilt {
    pub placed: Vec<(shared::construct::Pos, shared::construct::Cube)>,
    pub removed: Vec<shared::construct::Pos>,
    pub fell: Vec<shared::construct::Pos>,
}

impl FreshBuilt {
    pub fn is_empty(&self) -> bool {
        self.placed.is_empty() && self.removed.is_empty() && self.fell.is_empty()
    }
}

/// A building bitten: its identity, where the blast was (cm) and the cells it took.
pub type FreshCarve = (ObjId, [i32; 3], Cut);
