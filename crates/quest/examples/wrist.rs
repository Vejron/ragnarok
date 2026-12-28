//! The left wrist's panel as the headset lays it out (`quest::wrist`), written out as lines for
//! `vkengine`'s `shot` example to draw on the Mac, where there is no game:
//!
//! ```sh
//! cargo run -p quest --example wrist -- hurt /tmp/wrist.lines
//! cargo run --release -p vkengine --example shot -- --at 300,-528 --panel /tmp/wrist.lines --out wrist.png
//! ```
//!
//! The first argument is what the player is: `whole` (unhurt, a rifle in hand), `hurt` (an arm lost
//! and a leg's stump bleeding, reloading, in a link that is reconnecting, after two kills),
//! `driving` (in a car), `pilot` (flying a helicopter), `captain` (in a submarine at launch depth), `gunner` (at a tank's gun, loading), `battle` (as a regementsförvaltare in one, a tank and an ambulance of their side to the south-east and an enemy's ambulance to the north-west), `front` (the same in a front, one attack on its way to the north-east and another about to set out), `dead` or `ghost`. The second is the file to write (`hud::write_lines`).
//! The map is of Umeå round 300, -528, the player facing north-east, with an ally to the south, a
//! police car to the west and a bot that has just fired to the north.

use anyhow::{Result, bail};
use client_core::messages::ServerMessage;
use quest::wrist::{Gun, Life, Rotor, Seen, Voice, Wrist};
use quest::wrist::Around;
use shared::consts::{GHOST_BLOCK_ENEMY, HEAD_HP, KIND_BV206, KIND_POLICE_CAR, KIND_SOLDIER, KIND_TANK, LIMB_HP, TEAM_BLUE, TEAM_RED};
use shared::ranks::{LOSSES, RANKS};
use shared::items::{ITEM_AK5, ITEM_BANDAGE, ITEM_CARL_GUSTAF, ITEM_GRENADE, ITEM_NONE, ITEM_REVOLVER};
use shared::protocol::{ALARM_ATTACK, Front, FrontOrder, FrontPlace, FrontVehicle, ORDER_ATTACK, ORDER_RAID, ItemSlot, Kill, Loss, S_FRONT, S_TOLL, Toll, LIMB_ARM_L, LIMB_BLEED_SHIFT, LIMB_LEG_R, ProfileEntry, Profiles, S_KILL, S_PROFILES};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [state, out] = args.as_slice() else { bail!("usage: wrist <whole|hurt|driving|pilot|captain|gunner|battle|front|dead|ghost> <out.lines>") };
    let slots = [
        ItemSlot { item: ITEM_AK5, count: 1, ammo: 24 },
        ItemSlot { item: ITEM_REVOLVER, count: 1, ammo: 6 },
        ItemSlot { item: ITEM_GRENADE, count: 3, ammo: 0 },
        ItemSlot { item: ITEM_BANDAGE, count: 2, ammo: 0 },
        ItemSlot { item: ITEM_CARL_GUSTAF, count: 1, ammo: 0 },
    ];
    let at = [300.0, -528.0];
    let others = [(2, KIND_SOLDIER, [at[0] + 20.0, at[1] + 120.0]), (9, KIND_POLICE_CAR, [at[0] - 150.0, at[1] + 30.0])];
    let facing = [std::f32::consts::FRAC_1_SQRT_2, -std::f32::consts::FRAC_1_SQRT_2];
    let map = Some(Around { at, facing, north: [0.0, 1.0], others: &others });
    let whole = Seen { hp: 150, parts: [HEAD_HP, LIMB_HP, LIMB_HP, LIMB_HP, LIMB_HP], limbs: 0, progress: 0.0, slots: Some(&slots), selected: 0, life: Life::Alive, link: None, vehicle: None, gun: None, rotor: None, depth: None, map, voice: None };
    let mut wrist = Wrist::default();
    let me = Some(1);
    let profile = |id: u32, name: &str, team: u8, bot: bool| ProfileEntry { id, name: name.into(), color: 0, team, bot };
    wrist.heard(&ServerMessage::Profiles(Profiles { tag: S_PROFILES, players: vec![profile(1, "Quest", 1, false), profile(2, "Åsa", 1, false), profile(3, "Ragnar", 2, true)] }), me, 0.0);
    wrist.fired(3, [at[0] - 30.0, at[1] - 140.0], me, 2.5);
    let kill = |killer: u32, victim: u32, kills: u16| ServerMessage::Kill(Kill { tag: S_KILL, killer, victim, weapon: 0, killer_kills: kills, victim_deaths: 1, style: 0, yaw: 0, power: 0 });
    let seen = match state.as_str() {
        "whole" => whole,
        "hurt" => {
            wrist.heard(&kill(1, 2, 1), me, 1.0);
            wrist.heard(&kill(3, 1, 4), me, 2.0);
            let limbs = LIMB_ARM_L | LIMB_LEG_R | (LIMB_LEG_R << LIMB_BLEED_SHIFT);
            Seen { hp: 41, parts: [30, 0, 52, 18, 0], limbs, progress: 0.6, link: Some("Reconnecting: the server went quiet"), ..whole }
        }
        "voice" => Seen { voice: Some(Voice { channel: "AB12", heard: 2, talking: false, speaking: &[2], deaf: None }), ..whole },
        "driving" => Seen { vehicle: Some(("Volvo 240", 0.55)), selected: 4, ..whole },
        "pilot" => Seen { vehicle: Some(("Helicopter", 0.9)), rotor: Some(Rotor { lever: 0.53, speed: 0.97, low: false }), selected: 4, ..whole },
        "captain" => Seen { vehicle: Some(("Submarine", 1.0)), depth: Some(3.8), selected: 4, ..whole },
        "gunner" => Seen { vehicle: Some(("T-55", 0.8)), gun: Some(Gun { round: Some("HE"), range: Some(415.0), loaded: Some(0.4), ..Gun::default() }), selected: 4, ..whole },
        "battle" | "front" => {
            wrist.heard(&ServerMessage::Profiles(Profiles { tag: S_PROFILES, players: vec![profile(1, "Quest", TEAM_BLUE, false), profile(2, "Åsa", TEAM_BLUE, false), profile(3, "Ragnar", TEAM_RED, true)] }), me, 0.0);
            // Metres east and south of the player.
            let cm = |east: i32, south: i32| [(at[0] as i32 + east) * 100, (at[1] as i32 + south) * 100];
            let place = |name: &str, owner: u8, [x, z]: [i32; 2], home: u8| FrontPlace { name: name.into(), x, z, pole_x: x, pole_z: z, radius: 4_500, owner, taker: 0, progress: 0, contested: name == "Bridge", home, alarm: if name == "B3" { ALARM_ATTACK } else { 0 } };
            let vehicle = |id: u32, kind: u8, east: i32, south: i32| FrontVehicle { id, kind, x: cm(east, south)[0], z: cm(east, south)[1] };
            let front = state == "front";
            let places = if front {
                let half = |side: u8, letter: &str| (1..7).map(|n| place(&format!("{letter}{n}"), side, cm(if side == TEAM_BLUE { -130 } else { 130 }, n * 90 - 270), side)).collect::<Vec<_>>();
                [vec![place("Blue's", TEAM_BLUE, cm(-900, 0), TEAM_BLUE)], half(TEAM_BLUE, "B"), half(TEAM_RED, "R"), vec![place("Red's", TEAM_RED, cm(900, 0), TEAM_RED)]].concat()
            } else {
                [("West", TEAM_BLUE), ("Bridge", 0), ("Farm", TEAM_RED), ("East", TEAM_RED)].map(|(name, owner)| place(name, owner, [0, 0], 0)).into()
            };
            let order = |kind: u8, place: u8, [x, z]: [i32; 2], left: u8| FrontOrder { kind, place, x, z, left };
            let orders = if front { vec![order(ORDER_ATTACK, 8, cm(-60, 60), 0), order(ORDER_ATTACK, 10, cm(-900, 0), 32), order(ORDER_RAID, 13, cm(-100, 150), 0)] } else { Vec::new() };
            let next = if front { "Attack on The barley field sets out in 32 s" } else { "" }.into();
            wrist.heard(&ServerMessage::Front(Front { tag: S_FRONT, blue: "Blue".into(), red: "Red".into(), places, left: 754, blue_kills: 57, red_kills: 41, outcome: 0, vehicles: vec![vehicle(11, KIND_TANK, 60, 40), vehicle(12, KIND_BV206, 25, 75)], seen: vec![vehicle(21, KIND_BV206, -60, -70)], orders, next }), me, 2.5);
            let losses = LOSSES.iter().enumerate().map(|(n, &(kind, _))| Loss { kind, blue: 3 + n as u16 * 5, red: (LOSSES.len() - n) as u16 * 5, yours: n as u16 % 4 }).collect();
            wrist.heard(&ServerMessage::Toll(Toll { tag: S_TOLL, losses, merit: RANKS[10].merit }), me, 2.5);
            whole
        }
        "dead" => Seen { hp: 0, life: Life::Dead { rising: Some(2) }, ..whole },
        "ghost" => Seen { life: Life::Ghost { left: 37, block: GHOST_BLOCK_ENEMY }, slots: Some(&[ItemSlot { item: ITEM_NONE, count: 0, ammo: 0 }; 5]), ..whole },
        _ => bail!("no such state {state}"),
    };
    let lines = wrist.sheet(&seen, me, 3.0);
    std::fs::write(out, vkengine::hud::write_lines(lines))?;
    println!("{} lines", lines.len());
    Ok(())
}
