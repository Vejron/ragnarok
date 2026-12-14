//! Everyone on foot as the headset poses them (`quest::figures`), on the Mac: how long posing a crowd
//! takes, and a soldier's pose written out as joint matrices for `vkengine`'s `shot` example to draw.
//!
//! ```sh
//! cargo run --release -p quest --example figures -- bench
//! cargo run --release -p quest --example figures -- bodies
//! cargo run --release -p quest --example figures -- pose run 2.0 /tmp/run.joints 0,0,-6
//! cargo run --release -p vkengine --example shot -- --up 1.6 --pitch -10 \
//!   --model client/public/models/player.glb#body_soldier_man+weapon_ak5@=/tmp/run.joints
//! ```
//!
//! `bench` poses 50 soldiers, five of each of `CASES`, on sloped and bumpy ground, for 600 frames of
//! 1/72 s, seven times, first with none of them near the camera and then with 16 near (`NEAR`), whose
//! pose the near layer is laid on (`ik`: the feet stood on the ground, the grip, the kick, the sway
//! and the inertia), and prints each pass and the median: the time a frame of 50 takes.
//! `bodies` poses the same 50 on flat ground, 16 near, with ragdolls (`client_core::figure::ragdoll`,
//! as `world.rs` runs them): first all alive, then each dying or knocked down in turn
//! (`dying`), so that the eight a frame has room for are always moving, and prints each pass, the
//! median, what the ragdolls' own step took of it (`figures::ragdolls`), and how many moved.
//! `pose <case> <seconds> <file> <x,y,z>` poses one soldier as `case` for that many seconds, near the
//! camera on flat ground, and writes its pose, 12 little-endian floats a joint, standing that far from
//! the ground under `shot`'s eyes and looking along +x.

use anyhow::{Context, Result, bail};
use client_core::figure::ragdoll::{Dolls, Fallen};
use quest::figures::{Figures, Seen};
use shared::consts::{RUN_SPEED, WALK_SPEED};
use shared::items::{ITEM_AK5, ITEM_NONE};
use std::time::Instant;
use vkengine::models::Model;

/// What a soldier is seen doing: standing, aiming, reloading, walking, running, sidestepping,
/// crouching, crawling, swimming and shambling as a zombie.
const CASES: [&str; 10] = ["idle", "aim", "reload", "walk", "run", "strafe", "crouch", "crawl", "swim", "zombie"];

/// How many of the bench's 50 are near the camera in its second half: the browser's bench has 15 of
/// its 205 near.
const NEAR: usize = 16;

/// The bench's ground under (x, z), metres: sloped and bumpy, in singles as the terrain's heights are, so the feet have work to do.
fn slope(x: f64, z: f64) -> f64 {
    f64::from((0.22 * x - 0.15 * z + 0.12 * (1.3 * x).sin() * (0.9 * z).cos()) as f32)
}

/// The soldier seen doing `case`, looking north.
fn seen(case: &str) -> Result<Seen> {
    let stood = Seen { grounded: true, held: ITEM_AK5, ..Seen::default() };
    Ok(match case {
        "idle" => stood,
        "aim" => Seen { aiming: true, ..stood },
        "reload" => Seen { reloading: true, ..stood },
        "walk" => Seen { velocity: [0.0, -WALK_SPEED], ..stood },
        "run" => Seen { velocity: [0.0, -RUN_SPEED], ..stood },
        "strafe" => Seen { velocity: [RUN_SPEED, 0.0], ..stood },
        "crouch" => Seen { crouching: true, velocity: [0.0, -1.5], ..stood },
        "crawl" => Seen { prone: true, velocity: [0.0, -1.0], ..stood },
        "swim" => Seen { swim: 1, grounded: false, velocity: [0.0, -1.5], ..stood },
        "zombie" => Seen { zombie: true, held: ITEM_NONE, velocity: [0.0, -1.0], ..stood },
        _ => bail!("no case {case}: one of {CASES:?}"),
    })
}

/// Where a figure drawn by `shot` from the ground under its eyes stands at `at` ("x,y,z" from there,
/// metres), turned a quarter to look along +x, its pose placed from its capsule's centre by `offset`
/// and turned by `orientation`, as the headset draws it: the matrix its joints are moved by.
fn placed(at: &str, offset: [f32; 3], orientation: [f32; 4]) -> Result<vkengine::rig::Affine> {
    let at: Vec<f32> = at.split(',').map(str::parse).collect::<Result<_, _>>()?;
    let [x, y, z] = at[..] else { bail!("at is x,y,z") };
    let quarter = shared::quat::about_y(-std::f32::consts::FRAC_PI_2);
    let [qx, qy, qz, qw] = shared::quat::times(quarter, orientation);
    let offset = shared::quat::rotate(quarter, offset);
    let centre = shared::consts::STAND_CENTRE;
    let (xx, yy, zz, xy, xz, yz, wx, wy, wz) = (qx * qx, qy * qy, qz * qz, qx * qy, qx * qz, qy * qz, qw * qx, qw * qy, qw * qz);
    Ok([
        1.0 - 2.0 * (yy + zz), 2.0 * (xy - wz), 2.0 * (xz + wy), x + offset[0],
        2.0 * (xy + wz), 1.0 - 2.0 * (xx + zz), 2.0 * (yz - wx), y + centre + offset[1],
        2.0 * (xz - wy), 2.0 * (yz + wx), 1.0 - 2.0 * (xx + yy), z + offset[2],
    ])
}

/// What becomes of soldier `k` of the bench of bodies at `time` seconds: each lives 9 s of a 15 s
/// round, then dies, or (one in five) is knocked down for 3 s, the next a third of a second behind.
/// Whether they are dead, whether knocked down, and whether this is the first frame of it.
fn dying(k: usize, time: f64, dt: f64) -> (bool, bool, bool) {
    let at = |time: f64| (time + k as f64 * 0.3).rem_euclid(15.0);
    let (now, was) = (at(time), at(time - dt));
    let knocked = k.is_multiple_of(5);
    let gone = |t: f64| if knocked { (9.0..12.0).contains(&t) } else { t >= 9.0 };
    let started = gone(now) && !gone(was);
    if knocked { (false, gone(now), started) } else { (gone(now), false, started) }
}

/// The bench of bodies (`bodies` in the module's doc): 50 soldiers, `near` of them near the camera,
/// for seven passes of 600 frames, `dying` or all alive.
fn bodies(figures: &mut Figures, near: usize, deaths: bool) -> Result<()> {
    let physics = sim::Physics::new(&shared::world::WorldFile { version: shared::world::WORLD_VERSION, half_extent: 10_000, ..Default::default() })?;
    let mut dolls = Dolls::default();
    let mut joints = Vec::new();
    let centre = f64::from(shared::consts::STAND_CENTRE);
    let crowd: Vec<Seen> = (0..50).map(|k| Ok(Seen { position: [(k % 10) as f64 * 3.0 - 15.0, centre, (k / 10) as f64 * 3.0 - 7.5], ..seen(CASES[k % CASES.len()])? })).collect::<Result<_>>()?;
    let dt = 1.0 / 72.0;
    let mut time = 0.0;
    let (mut passes, mut stepping, mut most, mut moving) = (Vec::new(), Vec::new(), 0, 0);
    for pass in 0..7 {
        let (mut stepped, started) = (0.0, Instant::now());
        for _ in 0..600 {
            time += f64::from(dt);
            figures.begin(&mut dolls);
            joints.clear();
            let fates: Vec<(bool, bool, bool)> = (0..crowd.len()).map(|k| if deaths { dying(k, time, f64::from(dt)) } else { (false, false, false) }).collect();
            for (k, (seen, &(dead, down, started))) in crowd.iter().zip(&fates).enumerate() {
                // One in three deaths is a round's, told before the body drops; a knockdown is thrown east.
                if started && dead && k.is_multiple_of(3) {
                    dolls.kill(k as u32, shared::protocol::DEATH_BODY, k as f64, 6.0);
                }
                let velocity = if started && down { [3.0, 1.5, 0.0] } else { [0.0; 3] };
                dolls.see(Fallen { key: k as u32, intact: true, down, dead, at: seen.position, velocity, lost: 0 });
            }
            let ragdolls = Instant::now();
            let now = quest::figures::ragdolls(&mut dolls, &physics, [0.0, 1.6, 0.0], dt, Some(figures), None);
            stepped += ragdolls.elapsed().as_secs_f64();
            most = most.max(now);
            moving += now;
            for (k, (seen, &(dead, down, _))) in crowd.iter().zip(&fates).enumerate() {
                let seen = if dead || down { Seen { dead, prone: down || seen.prone, velocity: [0.0; 2], ..*seen } } else { *seen };
                figures.pose(k as u32, &seen, dt, k < near, &mut |_, _| 0.0, &mut dolls, &mut joints);
            }
        }
        let ms = started.elapsed().as_secs_f64() * 1e3;
        println!("{}, pass {pass}: {:.3} ms a frame of 50, the ragdolls' own {:.3} ms", if deaths { "dying" } else { "alive" }, ms / 600.0, stepped * 1e3 / 600.0);
        passes.push(ms / 600.0);
        stepping.push(stepped * 1e3 / 600.0);
    }
    passes.sort_by(f64::total_cmp);
    stepping.sort_by(f64::total_cmp);
    println!("{}: median {:.3} ms a frame of 50, the ragdolls' own {:.3} ms, {:.1} moving on average and {most} at most", if deaths { "dying" } else { "alive" }, passes[3], stepping[3], moving as f64 / 4200.0);
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let bytes = std::fs::read("client/public/models/player.glb").context("run from the repository's root")?;
    let mut figures = Figures::new(Model::read(&bytes)?.rig()?);
    let mut joints = Vec::new();
    let mut dolls = Dolls::default();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["bench"] => {
            // Each starts on its own spot of the slope, a metre and a half apart, and moves along it.
            let mut crowd: Vec<Seen> = (0..50)
                .map(|k| {
                    let seen = seen(CASES[k % CASES.len()])?;
                    let (x, z) = ((k % 10) as f64 * 1.5, (k / 10) as f64 * 1.5);
                    Ok(Seen { position: [x, slope(x, z) + f64::from(shared::consts::STAND_CENTRE), z], ..seen })
                })
                .collect::<Result<_>>()?;
            let dt = 1.0 / 72.0;
            for near in [0, NEAR] {
                let mut passes = Vec::new();
                for pass in 0..7 {
                    let started = Instant::now();
                    for _ in 0..600 {
                        figures.begin(&mut dolls);
                        joints.clear();
                        for seen in &mut crowd {
                            // On along the slope at the pace it is seen at, kept within 15 m.
                            let [x, _, z] = seen.position;
                            let (x, z) = ((x + f64::from(seen.velocity[0] * dt)).rem_euclid(15.0), (z + f64::from(seen.velocity[1] * dt)).rem_euclid(15.0));
                            seen.position = [x, slope(x, z) + f64::from(shared::consts::STAND_CENTRE), z];
                        }
                        for (id, seen) in crowd.iter().enumerate() {
                            figures.pose(id as u32 + pass * 100, seen, dt, id < near, &mut slope, &mut dolls, &mut joints);
                        }
                    }
                    let ms = started.elapsed().as_secs_f64() * 1e3;
                    println!("{near} near, pass {pass}: {ms:.1} ms, {:.3} ms a frame of 50", ms / 600.0);
                    passes.push(ms);
                }
                passes.sort_by(f64::total_cmp);
                println!("{near} near: median {:.1} ms, {:.3} ms a frame of 50", passes[3], passes[3] / 600.0);
            }
        }
        ["bodies"] => {
            bodies(&mut figures.clone(), NEAR, false)?;
            bodies(&mut figures, NEAR, true)?;
        }
        ["pose", case, seconds, out, at] => {
            let seen = seen(case)?;
            let dt = 1.0 / 72.0;
            let mut stood = None;
            for _ in 0..(seconds.parse::<f32>()? / dt) as usize {
                figures.begin(&mut dolls);
                joints.clear();
                stood = Some(figures.pose(1, &seen, dt, true, &mut |_, _| -f64::from(shared::consts::STAND_CENTRE), &mut dolls, &mut joints));
            }
            let stood = stood.context("posed for no time")?;
            let place = placed(at, stood.offset, stood.orientation)?;
            let bytes: Vec<u8> = joints.iter().flat_map(|joint| vkengine::rig::mul(&place, joint)).flat_map(|value| value.to_le_bytes()).collect();
            std::fs::write(out, bytes).with_context(|| format!("writing {out}"))?;
        }
        _ => bail!("usage: figures bench | figures bodies | figures pose <case> <seconds> <out.joints> <x,y,z>"),
    }
    Ok(())
}
