//! The menu in the headset (QUEST.md's "The menu"): who the player is and how they turn, chosen on a
//! panel ahead of the eyes with a pointer from the right hand and its trigger. It is the browser's
//! settings page for a headset: a name, an outfit's colour, what is carried at the start of a life
//! and the voice channel, which go to the server as the query it joins with
//! (`server/src/profile.rs`), and how the right stick turns the player. The choices are kept on the headset ([`Choices::read`],
//! [`Choices::written`]).

use crate::loading::Board;
use shared::consts::{DROP_AWAY, DROP_COMING, DROP_READY, DROP_SPENT, MAX_NAME_CHARS, PLAYER_COLOR_COUNT, TEAM_BLUE, TEAM_RED};
use shared::items::{HOTBAR_SLOTS, ITEM_COUNT, ITEM_NONE, STANDARD_LOADOUT, can_start_with};
use shared::protocol::Front;
use vkengine::hud::{Align, Line, Sheet, rgb};
use vkengine::maths::rotate;

/// The outfits' colours, as 0xRRGGBB, in the order the server numbers them: the browser's
/// `PLAYER_COLORS` (`client/src/profile.ts`), which a test holds this to.
pub const PLAYER_COLORS: [u32; PLAYER_COLOR_COUNT as usize] = [0xff5a5f, 0x2ec4b6, 0xffbe0b, 0x8338ec, 0x3a86ff, 0xfb5607, 0x06d6a0, 0xff006e, 0x8ac926, 0xff99c8, 0x7f5539, 0xf1faee];

/// How the right stick turns the player.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Turning {
    /// In steps of 30°, a step a push.
    #[default]
    Snap30,
    /// In steps of 45°.
    Snap45,
    /// Smoothly, as fast as the stick is pushed, up to [`SMOOTH_TURN`].
    Smooth,
}

/// How fast a stick pushed all the way turns the player smoothly, radians a second.
pub const SMOOTH_TURN: f32 = 2.5;

impl Turning {
    /// The step a push turns, radians; `None` when the turn is smooth.
    pub fn step(self) -> Option<f32> {
        match self {
            Self::Snap30 => Some(std::f32::consts::PI / 6.0),
            Self::Snap45 => Some(std::f32::consts::FRAC_PI_4),
            Self::Smooth => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Snap30 => "Snap 30°",
            Self::Snap45 => "Snap 45°",
            Self::Smooth => "Smooth",
        }
    }

    fn word(self) -> &'static str {
        match self {
            Self::Snap30 => "30",
            Self::Snap45 => "45",
            Self::Smooth => "smooth",
        }
    }
}

/// When the microphone sends what it hears on the voice channel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Talk {
    /// While the left hand is held up to the mouth, as a radio is.
    #[default]
    Hand,
    /// All the time, as the browser's microphone once switched on.
    Open,
}

impl Talk {
    fn label(self) -> &'static str {
        match self {
            Self::Hand => "Hand to mouth",
            Self::Open => "Always",
        }
    }

    fn word(self) -> &'static str {
        match self {
            Self::Hand => "hand",
            Self::Open => "open",
        }
    }
}

/// Which thumbsticks the player plays with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sticks {
    /// Both: the left walks and flies, the right turns and rises.
    #[default]
    Both,
    /// The right alone, for a controller whose left stick is broken: it walks and runs, flies what the
    /// left would and works an aircraft's lever pushed far up or down; turning is by the head or
    /// the body. The left stick is not read at all.
    Right,
}

impl Sticks {
    fn label(self) -> &'static str {
        match self {
            Self::Both => "Both",
            Self::Right => "Right only",
        }
    }

    fn word(self) -> &'static str {
        match self {
            Self::Both => "both",
            Self::Right => "right",
        }
    }
}

/// The side a player asks for in a battle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    #[default]
    Either,
    Blue,
    Red,
}

impl Side {
    /// The word for it in the choices' file, and in the query's `side`.
    fn word(self) -> &'static str {
        match self {
            Side::Either => "either",
            Side::Blue => "blue",
            Side::Red => "red",
        }
    }

    /// The side of team `team`, `Either` for one that is no side's.
    pub fn of(team: u8) -> Self {
        match team {
            TEAM_BLUE => Side::Blue,
            TEAM_RED => Side::Red,
            _ => Side::Either,
        }
    }
}

/// What the player chose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choices {
    /// Their name, empty for none: the server then names them after their number.
    pub name: String,
    /// Their outfit's colour, below [`PLAYER_COLOR_COUNT`]; `None` for the one the server picks.
    pub color: Option<u8>,
    /// What each slot of the hotbar holds at the start of a life, `ITEM_NONE` for nothing.
    pub loadout: [u8; HOTBAR_SLOTS],
    pub turning: Turning,
    /// The voice channel ([`VOICE_CODE_CHARS`] letters and digits, upper case): everyone who joined
    /// on the same one hears each other (`crate::voice`). `None` is no voice.
    pub voice: Option<String>,
    pub talk: Talk,
    pub sticks: Sticks,
    /// The side they want in a battle (GAME-MODES.md#the-battle); the server puts them on the one with fewer people for `Either`.
    pub side: Side,
}

/// Characters in a voice channel code: the server's `VOICE_CODE_CHARS` (`server/src/profile.rs`).
pub const VOICE_CODE_CHARS: usize = 4;

/// `ab12` as a voice channel code, `AB12`; `None` unless it is exactly [`VOICE_CODE_CHARS`] ASCII
/// letters and digits, as the server's `parse_voice` has it.
pub fn voice_code(text: &str) -> Option<String> {
    let text = text.trim();
    (text.len() == VOICE_CODE_CHARS && text.bytes().all(|byte| byte.is_ascii_alphanumeric())).then(|| text.to_ascii_uppercase())
}

impl Default for Choices {
    fn default() -> Self {
        Self { name: String::new(), color: None, loadout: STANDARD_LOADOUT, turning: Turning::default(), voice: None, talk: Talk::default(), sticks: Sticks::default(), side: Side::default() }
    }
}

impl Choices {
    /// The choices a file's text holds, one `name=value` to a line (`name`, `color`, `loadout` as
    /// five items with commas between, `turning` as `30`, `45` or `smooth`, `voice`). What is missing
    /// or does not read is left as it is by default.
    pub fn read(text: &str) -> Self {
        let mut choices = Self::default();
        for (key, value) in text.lines().filter_map(|line| line.split_once('=')) {
            match key.trim() {
                "name" => choices.name = value.trim().chars().take(MAX_NAME_CHARS).collect(),
                "color" => choices.color = value.trim().parse().ok().filter(|&color| color < PLAYER_COLOR_COUNT),
                "loadout" => {
                    let items: Vec<u8> = value.split(',').filter_map(|item| item.trim().parse().ok()).collect();
                    if let Ok(loadout) = <[u8; HOTBAR_SLOTS]>::try_from(items)
                        && loadout.iter().enumerate().all(|(i, &item)| item == ITEM_NONE || (can_start_with(item) && !loadout[..i].contains(&item)))
                    {
                        choices.loadout = loadout;
                    }
                }
                "voice" => choices.voice = voice_code(value),
                "talk" => {
                    if let Some(talk) = [Talk::Hand, Talk::Open].into_iter().find(|talk| talk.word() == value.trim()) {
                        choices.talk = talk;
                    }
                }
                "sticks" => {
                    if let Some(sticks) = [Sticks::Both, Sticks::Right].into_iter().find(|sticks| sticks.word() == value.trim()) {
                        choices.sticks = sticks;
                    }
                }
                "side" => {
                    if let Some(side) = [Side::Either, Side::Blue, Side::Red].into_iter().find(|side| side.word() == value.trim()) {
                        choices.side = side;
                    }
                }
                "turning" => {
                    if let Some(turning) = [Turning::Snap30, Turning::Snap45, Turning::Smooth].into_iter().find(|turning| turning.word() == value.trim()) {
                        choices.turning = turning;
                    }
                }
                _ => {}
            }
        }
        choices
    }

    /// The text [`Choices::read`] reads back.
    pub fn written(&self) -> String {
        let loadout: Vec<String> = self.loadout.iter().map(u8::to_string).collect();
        let mut text = format!("name={}\nloadout={}\nturning={}\ntalk={}\nsticks={}\nside={}\n", self.name, loadout.join(","), self.turning.word(), self.talk.word(), self.sticks.word(), self.side.word());
        if let Some(color) = self.color {
            text += &format!("color={color}\n");
        }
        if let Some(voice) = &self.voice {
            text += &format!("voice={voice}\n");
        }
        text
    }

    /// The query the server is joined with (`server/src/profile.rs`): as an ape, as everyone who
    /// plays from a headset is, with `spawn` asked for as where to start, metres, if there is one.
    pub fn query(&self, spawn: Option<[f64; 2]>) -> String {
        let mut query = String::from("ape=1");
        if !self.name.is_empty() {
            query += &format!("&name={}", escaped(&self.name));
        }
        if let Some(color) = self.color {
            query += &format!("&color={color}");
        }
        let loadout: Vec<String> = self.loadout.iter().map(u8::to_string).collect();
        query += &format!("&loadout={}", loadout.join(","));
        if let Some([x, z]) = spawn {
            query += &format!("&spawn={:.0},{:.0}", x * 100.0, z * 100.0);
        }
        if let Some(voice) = &self.voice {
            query += &format!("&voice={voice}");
        }
        if self.side != Side::Either {
            query += &format!("&side={}", self.side.word());
        }
        query
    }

    /// Whether `other` is the same player to the server: the same name, colour, loadout, voice
    /// channel and side, all of which it takes only as a player joins.
    fn same_player(&self, other: &Self) -> bool {
        (&self.name, self.color, self.loadout, &self.voice, self.side) == (&other.name, other.color, other.loadout, &other.voice, other.side)
    }
}

/// `text` as it may stand in a URL's query: letters, digits and `-_.~` as they are, every other
/// byte of its UTF-8 as `%XX`.
fn escaped(text: &str) -> String {
    text.bytes().map(|byte| if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) { char::from(byte).to_string() } else { format!("%{byte:02X}") }).collect()
}

/// What the menu was asked for by a pull of the trigger.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    Nothing,
    /// To join the game as the player chosen, or to join again as them if the game was joined as
    /// another. The menu has closed.
    Join,
    /// To go back to the game as it was. The menu has closed.
    Resume,
    /// To call the air drop of the player's side of a front, near where they stand (GAME-MODES.md#the-air-drop). The menu has closed.
    Drop,
}

/// What a spot on the panel does when the trigger is pulled on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Name,
    Colour(u8),
    Slot(usize),
    Turning(Turning),
    Voice,
    Talk(Talk),
    Sticks(Sticks),
    Side(Side),
    /// No voice channel.
    Silent,
    Join,
    Resume,
    Drop,
    Key(char),
    Space,
    Delete,
    Done,
}

/// A spot on the panel the pointer can press: its middle and size, metres.
#[derive(Clone, Copy, Debug)]
struct Spot {
    act: Act,
    middle: [f32; 2],
    size: [f32; 2],
}

impl Spot {
    fn holds(&self, at: [f32; 2]) -> bool {
        (at[0] - self.middle[0]).abs() <= self.size[0] * 0.5 && (at[1] - self.middle[1]).abs() <= self.size[1] * 0.5
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Main,
    /// The name being typed on the keyboard.
    Name,
    /// The voice channel's code being typed.
    Voice,
}

/// How wide and tall the panel is, metres.
const WIDTH: f32 = 0.9;
const HEIGHT: f32 = 1.02;
/// How tall its title's letters are and the rest's, metres.
const TITLE: f32 = 0.04;
const LETTER: f32 = 0.026;
/// Where the labels of the rows start, metres from the middle.
const LABELS: f32 = -0.4;
/// The keyboard's rows.
const KEYS: [&str; 3] = ["QWERTYUIOPÅ", "ASDFGHJKLÖÄ", "ZXCVBNM-"];
/// The voice channel keyboard's rows.
const CODE_KEYS: [&str; 4] = ["1234567890", "QWERTYUIOP", "ASDFGHJKL", "ZXCVBNM"];
/// A key's size and how far apart keys are, metres.
const KEY: f32 = 0.064;
const KEY_STEP: f32 = 0.072;
/// The pointer's dot, metres across.
const POINTER: f32 = 0.014;
/// The colours, as 0xRRGGBB.
const PLATE: u32 = 0x10_14_18;
const INK: u32 = 0xE8_F0_F4;
const DIM: u32 = 0x9A_A6_AE;
const BUTTON: u32 = 0x2A_34_40;
const HOVER: u32 = 0x40_56_6A;
const CHOSEN: u32 = 0x2C_6C_92;
const GO: u32 = 0x2E_8A_5A;
const TROUBLE: u32 = 0xF0_7A_6A;

/// The menu.
pub struct Menu {
    /// Whether it is shown.
    pub open: bool,
    page: Page,
    /// What the player has chosen so far.
    pub choices: Choices,
    /// What they joined the game as, if they have.
    joined: Option<Choices>,
    /// What blue and red are called in the battle last heard of.
    pub sides: [String; 2],
    /// How the air drop of the player's side stands in the front last heard of ([`drop_words`]), and whether its button has been pressed once.
    pub drop: Option<(String, bool)>,
    sure: bool,
    /// Why the game was left, if the link to it stopped.
    trouble: Option<String>,
    board: Board,
    /// Where the panel's middle hangs and how it is turned, this frame.
    hung: Option<([f32; 3], [f32; 4])>,
    /// The spots of the panel as last laid out.
    spots: Vec<Spot>,
    /// The voice channel's code as it is being typed.
    code: String,
    /// The spot the pointer is on, and where on the panel it points, metres from its middle.
    hover: Option<Act>,
    pointer: Option<[f32; 2]>,
    sheet: Sheet,
}

impl Menu {
    pub fn new(choices: Choices, open: bool) -> Self {
        Self { open, page: Page::Main, choices, joined: None, sides: ["Blue", "Red"].map(String::from), drop: None, sure: false, trouble: None, board: Board::default(), hung: None, spots: Vec::new(), code: String::new(), hover: None, pointer: None, sheet: Sheet::default() }
    }

    /// The game has been joined as the player now chosen.
    pub fn joined(&mut self) {
        self.joined = Some(self.choices.clone());
        self.trouble = None;
    }

    /// The link to the game has stopped, for `why`, and joining again by itself cannot help: the
    /// menu opens and says so, and its Play tries again.
    pub fn stopped(&mut self, why: &str) {
        if !self.open {
            self.toggle();
        }
        self.page = Page::Main;
        self.joined = None;
        self.trouble = Some(why.to_owned());
    }

    /// Opens it, ahead of the eyes, or closes it.
    pub fn toggle(&mut self) {
        self.open = !self.open;
        self.page = Page::Main;
        self.board = Board::default();
        self.hover = None;
        self.sure = false;
    }

    /// Where the panel's middle hangs and how it is turned (a unit quaternion x, y, z, w), for eyes at
    /// `eye` looking along `ahead`, about the same origin: ahead of them, staying put as they glance
    /// about ([`Board`]).
    pub fn hang(&mut self, eye: [f32; 3], ahead: [f32; 3]) -> ([f32; 3], [f32; 4]) {
        let hung = self.board.hung(eye, ahead);
        self.hung = Some(hung);
        hung
    }

    /// Points at the panel along the ray `from` along `along`, about the origin it was hung about,
    /// if the hand is tracked, with the trigger `pulled` this frame. Gives what that asked for, and
    /// whether the pointer has come onto a spot it was not on, for the hand to feel.
    pub fn point(&mut self, ray: Option<([f32; 3], [f32; 3])>, pulled: bool) -> (Asked, bool) {
        let at = ray.zip(self.hung).and_then(|((from, along), (middle, turn))| on_panel(from, along, middle, turn));
        let hover = at.and_then(|at| self.spots.iter().find(|spot| spot.holds(at))).map(|spot| spot.act);
        let touched = hover.is_some() && hover != self.hover;
        self.pointer = at.filter(|at| at[0].abs() <= WIDTH * 0.5 && at[1].abs() <= HEIGHT * 0.5);
        self.hover = hover;
        let asked = match hover.filter(|_| pulled) {
            Some(act) => self.act(act),
            None => Asked::Nothing,
        };
        (asked, touched)
    }

    fn act(&mut self, act: Act) -> Asked {
        if self.page == Page::Voice {
            return self.act_on_code(act);
        }
        // There is one air drop a round: the first press asks, and only the next one calls it.
        let sure = std::mem::take(&mut self.sure);
        let name = &mut self.choices.name;
        match act {
            Act::Drop if sure => {
                self.open = false;
                return Asked::Drop;
            }
            Act::Drop => self.sure = true,
            Act::Name => self.page = Page::Name,
            Act::Voice => {
                self.code = self.choices.voice.clone().unwrap_or_default();
                self.page = Page::Voice;
            }
            Act::Silent => {}
            Act::Talk(talk) => self.choices.talk = talk,
            Act::Sticks(sticks) => self.choices.sticks = sticks,
            Act::Side(side) => self.choices.side = side,
            Act::Colour(color) => self.choices.color = Some(color),
            Act::Slot(slot) => self.choices.loadout[slot] = next_item(&self.choices.loadout, slot),
            Act::Turning(turning) => self.choices.turning = turning,
            Act::Key(key) if name.chars().count() < MAX_NAME_CHARS => {
                // A word starts with a capital, and goes on in small letters.
                let starts = name.is_empty() || name.ends_with([' ', '-']);
                name.extend(if starts { key.to_uppercase().collect::<Vec<_>>() } else { key.to_lowercase().collect() });
            }
            Act::Key(_) => {}
            Act::Space => {
                if !name.is_empty() && !name.ends_with(' ') && name.chars().count() < MAX_NAME_CHARS {
                    name.push(' ');
                }
            }
            Act::Delete => {
                name.pop();
            }
            Act::Done => {
                *name = name.trim().to_owned();
                self.page = Page::Main;
            }
            Act::Join => {
                self.open = false;
                return Asked::Join;
            }
            Act::Resume => {
                self.open = false;
                return Asked::Resume;
            }
        }
        Asked::Nothing
    }

    /// A press on the voice channel's keyboard: a code is kept only once it is whole.
    fn act_on_code(&mut self, act: Act) -> Asked {
        match act {
            Act::Key(key) if self.code.len() < VOICE_CODE_CHARS => self.code.push(key),
            Act::Delete => {
                self.code.pop();
            }
            Act::Silent => {
                self.choices.voice = None;
                self.page = Page::Main;
            }
            Act::Done => {
                self.choices.voice = voice_code(&self.code);
                self.page = Page::Main;
            }
            _ => {}
        }
        Asked::Nothing
    }

    /// Lays the panel out as it stands, with the pointer on it: its lines, about its middle, its face
    /// its +z.
    pub fn lines(&mut self) -> &[Line] {
        self.spots.clear();
        self.sheet.clear();
        self.sheet.plate([0.0, 0.0], [WIDTH, HEIGHT], 0.03, 0.0, rgb(PLATE, 0.9));
        match self.page {
            Page::Main => self.main(),
            Page::Name => self.keyboard(),
            Page::Voice => self.code_keyboard(),
        }
        if let Some(at) = self.pointer {
            self.sheet.dot(at, POINTER, rgb(0xFF_FF_FF, 0.95));
        }
        &self.sheet.lines
    }

    fn main(&mut self) {
        let top = HEIGHT * 0.5;
        self.sheet.text([LABELS, top - 0.075], TITLE, rgb(INK, 1.0), "Ragnarok", Align::Left);
        self.sheet.text([WIDTH * 0.5 - 0.05, top - 0.07], LETTER * 0.8, rgb(DIM, 1.0), "Point, and pull the trigger", Align::Right);
        if let Some(why) = &self.trouble {
            let said = crate::loading::wrapped(&format!("Left the game: {why}"), LETTER * 0.75, WIDTH - 0.1, 1);
            if let Some(line) = said.first() {
                self.sheet.text([LABELS, top - 0.115], LETTER * 0.75, rgb(TROUBLE, 1.0), line, Align::Left);
            }
        }

        let row = |i: f32| top - 0.16 - i * 0.095;
        let label = |sheet: &mut Sheet, i: f32, text: &str| sheet.text([LABELS, row(i) - LETTER * 0.5], LETTER, rgb(DIM, 1.0), text, Align::Left);

        label(&mut self.sheet, 0.0, "Name");
        let name = if self.choices.name.is_empty() { "None: pick one".to_owned() } else { self.choices.name.clone() };
        self.button(Act::Name, [0.06, row(0.0)], [0.56, 0.065], &name, false);

        label(&mut self.sheet, 1.0, "Colour");
        for (i, &colour) in PLAYER_COLORS.iter().enumerate() {
            let middle = [-0.2 + i as f32 * 0.052, row(1.0)];
            let act = Act::Colour(i as u8);
            self.spots.push(Spot { act, middle, size: [0.05, 0.06] });
            if self.choices.color == Some(i as u8) {
                self.sheet.ring(middle, 0.052, 0.007, rgb(INK, 1.0));
            } else if self.hover == Some(act) {
                self.sheet.ring(middle, 0.052, 0.005, rgb(DIM, 1.0));
            }
            self.sheet.dot(middle, 0.036, rgb(colour, 1.0));
        }

        label(&mut self.sheet, 2.0, "Carried");
        for slot in 0..HOTBAR_SLOTS {
            let middle = [-0.17 + slot as f32 * 0.117, row(2.0) - 0.01];
            let act = Act::Slot(slot);
            self.spots.push(Spot { act, middle, size: [0.105, 0.1] });
            let plate = if self.hover == Some(act) { HOVER } else { BUTTON };
            self.sheet.plate(middle, [0.105, 0.1], 0.012, 0.0, rgb(plate, 1.0));
            let item = self.choices.loadout[slot];
            if item == ITEM_NONE {
                self.sheet.text([middle[0], middle[1] - LETTER * 0.3], LETTER * 0.7, rgb(DIM, 1.0), "Empty", Align::Centre);
            } else {
                self.sheet.icon(item, [middle[0], middle[1] + 0.012], 0.055, rgb(0xFF_FF_FF, 1.0));
                self.sheet.text([middle[0], middle[1] - 0.042], LETTER * 0.62, rgb(INK, 1.0), crate::wrist::short(item), Align::Centre);
            }
        }

        label(&mut self.sheet, 3.1, "Turning");
        for (i, turning) in [Turning::Snap30, Turning::Snap45, Turning::Smooth].into_iter().enumerate() {
            let chosen = self.choices.turning == turning;
            self.button(Act::Turning(turning), [-0.12 + i as f32 * 0.19, row(3.1)], [0.175, 0.06], turning.label(), chosen);
        }

        label(&mut self.sheet, 4.1, "Voice");
        let voice = self.choices.voice.as_deref().map_or("Off: pick a channel".to_owned(), |code| format!("Channel {code}"));
        self.button(Act::Voice, [0.06, row(4.1)], [0.56, 0.065], &voice, false);

        label(&mut self.sheet, 5.1, "Talking");
        for (talk, middle, width) in [(Talk::Hand, -0.06, 0.32), (Talk::Open, 0.22, 0.2)] {
            let chosen = self.choices.talk == talk;
            self.button(Act::Talk(talk), [middle, row(5.1)], [width, 0.06], talk.label(), chosen);
        }

        label(&mut self.sheet, 6.1, "Sticks");
        for (sticks, middle, width) in [(Sticks::Both, -0.06, 0.2), (Sticks::Right, 0.18, 0.26)] {
            let chosen = self.choices.sticks == sticks;
            self.button(Act::Sticks(sticks), [middle, row(6.1)], [width, 0.06], sticks.label(), chosen);
        }

        label(&mut self.sheet, 7.1, "Side");
        let [blue, red] = self.sides.clone();
        for (side, name, middle, width) in [(Side::Either, "Either", -0.155, 0.105), (Side::Blue, &blue, 0.03, 0.25), (Side::Red, &red, 0.29, 0.25)] {
            let chosen = self.choices.side == side;
            self.button(Act::Side(side), [middle, row(7.1)], [width, 0.06], name, chosen);
        }

        let bottom = -HEIGHT * 0.5 + 0.065;
        match self.joined.as_ref().map(|joined| joined.same_player(&self.choices)) {
            None => self.go(Act::Join, [0.0, bottom], "Play"),
            Some(false) => {
                self.go(Act::Join, [-0.13, bottom], "Join again as this");
                self.button(Act::Resume, [0.2, bottom], [0.2, 0.07], "Back", false);
            }
            Some(true) => match self.drop.clone() {
                None => self.go(Act::Resume, [0.0, bottom], "Back to the game"),
                Some((words, ready)) => {
                    self.go(Act::Resume, [-0.18, bottom], "Back to the game");
                    if ready {
                        self.button(Act::Drop, [0.2, bottom], [0.3, 0.07], if self.sure { "Drop it here?" } else { &words }, self.sure);
                    } else {
                        self.sheet.text([0.2, bottom - LETTER * 0.5], LETTER, rgb(DIM, 1.0), &words, Align::Centre);
                    }
                }
            },
        }
    }

    fn keyboard(&mut self) {
        let top = HEIGHT * 0.5;
        self.sheet.text([LABELS, top - 0.075], TITLE, rgb(INK, 1.0), "Your name", Align::Left);
        let field = [0.0, top - 0.15];
        self.sheet.plate(field, [WIDTH - 0.1, 0.07], 0.012, 0.0, rgb(BUTTON, 1.0));
        let typed = format!("{}_", self.choices.name);
        self.sheet.text([LABELS + 0.02, field[1] - TITLE * 0.4], TITLE * 0.9, rgb(INK, 1.0), &typed, Align::Left);
        for (r, keys) in KEYS.iter().enumerate() {
            let count = keys.chars().count() as f32;
            let y = top - 0.25 - r as f32 * (KEY_STEP + 0.006);
            for (k, key) in keys.chars().enumerate() {
                let x = (k as f32 - (count - 1.0) * 0.5) * KEY_STEP;
                self.button(Act::Key(key), [x, y], [KEY, KEY], &key.to_string(), false);
            }
        }
        let bottom = -HEIGHT * 0.5 + 0.065;
        self.button(Act::Space, [-0.17, bottom], [0.3, 0.07], "Space", false);
        self.button(Act::Delete, [0.08, bottom], [0.16, 0.07], "Delete", false);
        self.go(Act::Done, [0.27, bottom], "Done");
    }

    /// The voice channel's keyboard: everyone who joins on the same code hears each other.
    fn code_keyboard(&mut self) {
        let top = HEIGHT * 0.5;
        self.sheet.text([LABELS, top - 0.075], TITLE, rgb(INK, 1.0), "Voice channel", Align::Left);
        let field = [0.0, top - 0.15];
        self.sheet.plate(field, [WIDTH - 0.1, 0.07], 0.012, 0.0, rgb(BUTTON, 1.0));
        let typed: String = self.code.chars().chain(std::iter::repeat('_')).take(VOICE_CODE_CHARS).collect();
        self.sheet.text([LABELS + 0.02, field[1] - TITLE * 0.4], TITLE * 0.9, rgb(INK, 1.0), &typed, Align::Left);
        for (r, keys) in CODE_KEYS.iter().enumerate() {
            let count = keys.chars().count() as f32;
            let y = top - 0.25 - r as f32 * (KEY_STEP + 0.006);
            for (k, key) in keys.chars().enumerate() {
                let x = (k as f32 - (count - 1.0) * 0.5) * KEY_STEP;
                self.button(Act::Key(key), [x, y], [KEY, KEY], &key.to_string(), false);
            }
        }
        let bottom = -HEIGHT * 0.5 + 0.065;
        self.sheet.text([0.0, bottom + 0.09], LETTER * 0.8, rgb(DIM, 1.0), "Everyone who joins on the same code hears each other", Align::Centre);
        self.button(Act::Silent, [-0.2, bottom], [0.24, 0.07], "No voice", false);
        self.button(Act::Delete, [0.04, bottom], [0.16, 0.07], "Delete", false);
        if self.code.len() == VOICE_CODE_CHARS {
            self.go(Act::Done, [0.25, bottom], "Done");
        }
    }

    /// A button for `act` with `text` on it: filled in the chosen colour when `chosen`.
    fn button(&mut self, act: Act, middle: [f32; 2], size: [f32; 2], text: &str, chosen: bool) {
        self.spots.push(Spot { act, middle, size });
        let plate = if chosen { CHOSEN } else if self.hover == Some(act) { HOVER } else { BUTTON };
        self.sheet.plate(middle, size, 0.012, 0.0, rgb(plate, 1.0));
        // A long text is written smaller, to keep inside the button.
        let letter = LETTER * ((size[0] - 0.02) / vkengine::hud::width_of(text, LETTER)).min(1.0);
        self.sheet.text([middle[0], middle[1] - letter * 0.5], letter, rgb(INK, 1.0), text, Align::Centre);
    }

    /// The button that goes on, green.
    fn go(&mut self, act: Act, middle: [f32; 2], text: &str) {
        let size = [vkengine::hud::width_of(text, LETTER) + 0.08, 0.07];
        self.spots.push(Spot { act, middle, size });
        let alpha = if self.hover == Some(act) { 1.0 } else { 0.85 };
        self.sheet.plate(middle, size, 0.014, 0.0, rgb(GO, alpha));
        self.sheet.text([middle[0], middle[1] - LETTER * 0.5], LETTER, rgb(0xFF_FF_FF, 1.0), text, Align::Centre);
    }
}

/// How the air drop of the player's side stands, in the words of the button that calls it, and whether it can be, as the browser's
/// `dropWords` (`front.ts`); `None` in a battle without one.
pub fn drop_words(front: &Front) -> Option<(String, bool)> {
    let words = match front.drop {
        DROP_READY => return Some(("Air drop".into(), true)),
        DROP_AWAY => "No plane yet".into(),
        DROP_COMING => format!("Air drop {}:{:02}", front.drop_left / 60, front.drop_left % 60),
        DROP_SPENT => "Air drop used".into(),
        _ => return None,
    };
    Some((words, false))
}

/// Where the ray `from` along `along` meets the face of a panel whose middle is `middle`, turned
/// by `turn`, metres from its middle along its own right and up; `None` if it points away from it.
fn on_panel(from: [f32; 3], along: [f32; 3], middle: [f32; 3], turn: [f32; 4]) -> Option<[f32; 2]> {
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let face = rotate(turn, [0.0, 0.0, 1.0]);
    let towards = dot(along, face);
    if towards > -1e-4 {
        return None;
    }
    let to_middle = [middle[0] - from[0], middle[1] - from[1], middle[2] - from[2]];
    let distance = dot(to_middle, face) / towards;
    if distance <= 0.0 {
        return None;
    }
    let off = [from[0] + along[0] * distance - middle[0], from[1] + along[1] * distance - middle[1], from[2] + along[2] * distance - middle[2]];
    Some([dot(off, rotate(turn, [1.0, 0.0, 0.0])), dot(off, rotate(turn, [0.0, 1.0, 0.0]))])
}

/// What slot `slot` of `loadout` holds after a press: the next item a player may start with that no
/// other slot holds, by id, and nothing after the last.
fn next_item(loadout: &[u8; HOTBAR_SLOTS], slot: usize) -> u8 {
    let free = |item: u8| item == ITEM_NONE || (can_start_with(item) && !loadout.iter().enumerate().any(|(i, &held)| i != slot && held == item));
    let after = loadout[slot];
    (1..=ITEM_COUNT).map(|step| ((u16::from(after) + u16::from(step)) % u16::from(ITEM_COUNT)) as u8).find(|&item| free(item)).unwrap_or(after)
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::items::{ITEM_AK5, ITEM_BRICKS, ITEM_DRONE, ITEM_FLARE, ITEM_GOLDEN_EGG, ITEM_GRENADE, ITEM_SNIPER};

    #[test]
    fn the_outfits_colours_are_the_browsers() {
        let browser = include_str!("../../../client/src/profile.ts");
        let hexes: Vec<u32> = browser.split("hex: 0x").skip(1).map(|rest| u32::from_str_radix(&rest[..6], 16).unwrap()).collect();
        assert_eq!(hexes, PLAYER_COLORS);
    }

    #[test]
    fn a_voice_code_is_as_long_as_the_servers() {
        let server = include_str!("../../server/src/profile.rs");
        assert!(server.contains(&format!("pub const VOICE_CODE_CHARS: usize = {VOICE_CODE_CHARS};")));
    }

    #[test]
    fn choices_are_kept_and_read_back_and_junk_is_left_out() {
        let choices = Choices { name: "Åsa Ek".into(), color: Some(3), loadout: [ITEM_AK5, ITEM_NONE, ITEM_GRENADE, ITEM_DRONE, ITEM_BRICKS], turning: Turning::Smooth, voice: Some("AB12".into()), talk: Talk::Open, sticks: Sticks::Right, side: Side::Blue };
        assert_eq!(Choices::read(&choices.written()), choices);
        assert_eq!(Choices::read(""), Choices::default());
        let junk = Choices::read("color=12\nloadout=2,2,0,0,0\nturning=sideways\nname=abcdefghijklmnopqrstu\nvoice=AB-1");
        assert_eq!((junk.color, junk.loadout, junk.turning, junk.name.as_str(), junk.voice), (None, STANDARD_LOADOUT, Turning::Snap30, "abcdefghijklmnop", None));
        assert_eq!(Choices::read("voice=ab12").voice.as_deref(), Some("AB12"));
        assert_eq!(Choices::read("loadout=6,0,0,0,0").loadout, STANDARD_LOADOUT, "the golden egg is won, not carried in");
    }

    #[test]
    fn the_query_joins_as_an_ape_with_the_name_escaped_the_colour_loadout_spawn_and_voice_channel() {
        let choices = Choices { name: "Åsa Ek".into(), color: Some(3), loadout: [ITEM_AK5, ITEM_NONE, ITEM_GRENADE, ITEM_DRONE, ITEM_BRICKS], turning: Turning::Snap45, voice: Some("AB12".into()), talk: Talk::Hand, sticks: Sticks::Both, side: Side::Red };
        assert_eq!(choices.query(Some([300.0, -520.0])), "ape=1&name=%C3%85sa%20Ek&color=3&loadout=2,0,3,8,11&spawn=30000,-52000&voice=AB12&side=red");
        assert_eq!(Choices::default().query(None), format!("ape=1&loadout={}", STANDARD_LOADOUT.map(|item| item.to_string()).join(",")));
    }

    #[test]
    fn a_slot_steps_through_the_items_none_of_the_others_hold_and_then_nothing() {
        let loadout = [ITEM_AK5, ITEM_SNIPER, ITEM_FLARE, ITEM_DRONE, ITEM_BRICKS];
        let mut seen = vec![loadout[4]];
        let mut now = loadout;
        loop {
            now[4] = next_item(&now, 4);
            if now[4] == loadout[4] {
                break;
            }
            seen.push(now[4]);
        }
        assert!(seen.contains(&ITEM_NONE) && seen.contains(&ITEM_GRENADE));
        assert!(!seen.contains(&ITEM_AK5) && !seen.contains(&ITEM_GOLDEN_EGG), "{seen:?}");
        let mut sorted = seen.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), seen.len(), "each once a round");
    }

    /// Where the pointer must be held to press `act` on the menu as it is now laid out: from 1 m in
    /// front of the panel's middle, which hangs 1.4 m ahead of eyes at the origin looking along -z.
    fn aim_at(menu: &mut Menu, act: Act) -> ([f32; 3], [f32; 3]) {
        let (middle, _) = menu.hang([0.0, 1.6, 0.0], [0.0, 0.0, -1.0]);
        menu.lines();
        let spot = menu.spots.iter().find(|spot| spot.act == act).copied().unwrap_or_else(|| panic!("no {act:?} on the panel"));
        let from = [middle[0], middle[1], middle[2] + 1.0];
        let target = [middle[0] + spot.middle[0], middle[1] + spot.middle[1], middle[2]];
        let along = [target[0] - from[0], target[1] - from[1], target[2] - from[2]];
        let length = (along[0] * along[0] + along[1] * along[1] + along[2] * along[2]).sqrt();
        (from, along.map(|c| c / length))
    }

    fn press(menu: &mut Menu, act: Act) -> Asked {
        let ray = aim_at(menu, act);
        let (_, touched) = menu.point(Some(ray), false);
        assert!(touched || menu.hover == Some(act));
        menu.point(Some(ray), true).0
    }

    #[test]
    fn a_name_is_typed_a_colour_and_a_turning_chosen_and_the_game_joined_and_then_joined_again_as_another() {
        let mut menu = Menu::new(Choices::default(), true);
        assert_eq!(press(&mut menu, Act::Name), Asked::Nothing);
        for key in ['B', 'J', 'Ö', 'R', 'N'] {
            press(&mut menu, Act::Key(key));
        }
        press(&mut menu, Act::Space);
        press(&mut menu, Act::Key('E'));
        press(&mut menu, Act::Key('K'));
        press(&mut menu, Act::Delete);
        press(&mut menu, Act::Done);
        assert_eq!(menu.choices.name, "Björn E");
        press(&mut menu, Act::Colour(5));
        press(&mut menu, Act::Turning(Turning::Smooth));
        assert_eq!((menu.choices.color, menu.choices.turning), (Some(5), Turning::Smooth));
        assert_eq!(press(&mut menu, Act::Join), Asked::Join);
        assert!(!menu.open);
        menu.joined();

        // Opened again, a change of turning or of sticks alone goes back to the game; a new colour joins again.
        menu.toggle();
        press(&mut menu, Act::Turning(Turning::Snap45));
        press(&mut menu, Act::Sticks(Sticks::Right));
        assert_eq!(menu.choices.sticks, Sticks::Right);
        menu.lines();
        assert!(menu.spots.iter().all(|spot| spot.act != Act::Join));
        press(&mut menu, Act::Colour(1));
        assert_eq!(press(&mut menu, Act::Join), Asked::Join);
    }

    #[test]
    fn the_air_drop_is_called_by_a_second_press_and_not_while_there_is_none_to_call() {
        let mut menu = Menu::new(Choices::default(), true);
        menu.joined();
        menu.drop = Some(("Air drop 1:20".into(), false));
        menu.lines();
        assert!(menu.sheet.said().contains("Air drop 1:20") && menu.spots.iter().all(|spot| spot.act != Act::Drop));
        menu.drop = Some(("Air drop".into(), true));
        assert_eq!(press(&mut menu, Act::Drop), Asked::Nothing);
        // Something else pressed in between, it asks again.
        press(&mut menu, Act::Turning(Turning::Snap45));
        assert_eq!(press(&mut menu, Act::Drop), Asked::Nothing);
        menu.lines();
        assert!(menu.sheet.said().contains("Drop it here?"));
        assert_eq!(press(&mut menu, Act::Drop), Asked::Drop);
        assert!(!menu.open);
    }

    #[test]
    fn a_stopped_link_opens_the_menu_saying_why_and_play_joins_again() {
        let mut menu = Menu::new(Choices::default(), false);
        menu.joined();
        menu.stopped("the server runs other rules than this app, and a great deal more besides that will not fit on one line");
        assert!(menu.open);
        let said = menu.lines().len();
        assert!(said > 0 && menu.sheet.said().contains("Left the game: the server runs other rules"));
        assert!(menu.sheet.said().lines().any(|line| line.starts_with("Left the game") && line.ends_with("...")));
        assert_eq!(press(&mut menu, Act::Join), Asked::Join);
        menu.joined();
        menu.toggle();
        menu.lines();
        assert!(!menu.sheet.said().contains("Left the game"));
    }

    #[test]
    fn a_voice_channel_is_typed_and_kept_only_when_whole_and_joining_on_it_joins_again() {
        let mut menu = Menu::new(Choices::default(), true);
        menu.joined();
        press(&mut menu, Act::Voice);
        for key in ['A', 'B', '1'] {
            press(&mut menu, Act::Key(key));
        }
        menu.lines();
        assert!(menu.spots.iter().all(|spot| spot.act != Act::Done), "three characters are not a code");
        press(&mut menu, Act::Key('2'));
        press(&mut menu, Act::Done);
        assert_eq!(menu.choices.voice.as_deref(), Some("AB12"));
        menu.lines();
        assert!(menu.sheet.said().contains("Channel AB12"));
        assert_eq!(press(&mut menu, Act::Join), Asked::Join, "the server takes a channel only as a player joins");
        menu.joined();
        menu.toggle();
        press(&mut menu, Act::Talk(Talk::Open));
        assert_eq!(menu.choices.talk, Talk::Open);
        press(&mut menu, Act::Voice);
        press(&mut menu, Act::Silent);
        assert_eq!(menu.choices.voice, None);
    }

    #[test]
    fn a_pointer_off_the_panel_or_pointing_away_presses_nothing() {
        let mut menu = Menu::new(Choices::default(), true);
        let (from, along) = aim_at(&mut menu, Act::Join);
        assert_eq!(menu.point(Some((from, along.map(|c| -c))), true), (Asked::Nothing, false));
        assert_eq!(menu.point(Some((from, [1.0, 0.0, 0.0])), true), (Asked::Nothing, false));
        assert_eq!(menu.point(None, true), (Asked::Nothing, false));
        assert!(menu.open);
    }

    #[test]
    fn everything_on_the_panel_fits_on_it() {
        let mut menu = Menu::new(Choices { name: "Wwwwwwwwwwwwwwww".into(), ..Choices::default() }, true);
        menu.sides = ["Grubbes demokratiska front", "Backens frihetskämpar"].map(String::from);
        for page in [Page::Main, Page::Name, Page::Voice] {
            menu.code = "WWW".into();
            menu.page = page;
            menu.lines();
            for spot in &menu.spots {
                assert!(spot.middle[0].abs() + spot.size[0] * 0.5 <= WIDTH * 0.5 && spot.middle[1].abs() + spot.size[1] * 0.5 <= HEIGHT * 0.5, "{spot:?} on {page:?}");
            }
        }
        // The spots of a page do not overlap, with the air drop's button among them.
        menu.page = Page::Main;
        menu.joined();
        menu.drop = Some(("Air drop".into(), true));
        menu.lines();
        for (i, a) in menu.spots.iter().enumerate() {
            for b in &menu.spots[i + 1..] {
                let apart = (a.middle[0] - b.middle[0]).abs() >= (a.size[0] + b.size[0]) * 0.5 - 1e-4 || (a.middle[1] - b.middle[1]).abs() >= (a.size[1] + b.size[1]) * 0.5 - 1e-4;
                assert!(apart, "{a:?} and {b:?}");
            }
        }
    }
}
