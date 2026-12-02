# Smoke: a tank's smoke dischargers

A tank can hide itself. Its gunner presses X (or SMOKE on a touch screen) and the dischargers on the
turret throw a salvo of four canisters in a fan ahead of where the turret points. They land 20-30 m
out and each grows into a white cloud 14 m across, standing on the ground, for 30 seconds. Behind the
screen the tank can back away, turn or move to a new position without being seen.

Players cannot see through it because it is drawn thick. Bots cannot see through it because the
server checks every line of sight against the clouds. Bullets and shells still pass through: smoke
hides, it does not protect.

## Who has them

| Vehicle | Worked from | Throws along |
|---|---|---|
| Tank (`tank.rs`) | the gunner (seat 1), or the driver alone in it | the turret |
| Strv 122 (`strv122.rs`) | the gunner (seat 1), or the driver alone in it | the turret |
| Strv 103 (`strv.rs`) | the driver, who also fires the gun | the hull |

Each carries `SMOKE_SALVOS` (2) salvos, `SMOKE_COOLDOWN_TICKS` (3 s) apart. The crew reloads them
all `SMOKE_RELOAD_TICKS` (60 s) after the last one was thrown. The key is X while seated; on foot X
still holsters the gun.

## The numbers (`crates/shared/src/consts.rs`)

| Constant | Value | What |
|---|---|---|
| `SMOKE_CANISTERS` | 4 | canisters a salvo |
| `SMOKE_FAN` | 1.2 rad | the arc they are fanned across |
| `SMOKE_SPEED`, `SMOKE_LIFT` | 16 m/s, 0.45 rad | how they are thrown, on top of the tank's own velocity |
| `SMOKE_TICKS` | 30 s | how long a canister smokes |
| `SMOKE_BLOOM_TICKS` | 3 s | how long its cloud takes to grow to full size |
| `SMOKE_THIN_TICKS` | 5 s | how long it takes to thin away at the end |
| `SMOKE_RADIUS` | 7 m | the cloud's radius at full size |
| `SMOKE_RISE` | 4 m | how high the cloud's middle stands over the canister |

## On the server

- **Firing** is a mount like any other (`smoke_dischargers` in `vehicles.rs`): `Fire::Salvo`, a new
  way of firing that throws `count` projectiles fanned evenly about the mount's heading
  (`gunnery.rs`). The turrets' dischargers ride the turret (`Muzzle::Pintle`, `Aim::Fixed`), so they
  throw where it points. They are `Show::Hidden`: the snapshot does not show them.
- **A canister** is a projectile, `PROJECTILE_SMOKE`, that flies under gravity and stops where it
  meets something (`Sticks`, as a flare does), passing through the vehicle that threw it. It does not
  burst; when its `ttl` runs out it is gone. Canisters are not counted against the hand grenades'
  cap (`projectiles::count`).
- **The cloud** is a ball worked out from the canister's `ttl` alone (`smoke_cloud` in
  `bots/senses.rs`): its radius grows as the square root of its age over `SMOKE_BLOOM_TICKS` and
  shrinks to nothing over the last `SMOKE_THIN_TICKS`.
- **Sight**: `smoke_hides(world, eye, at)` is true when the line from a bot's eye to someone passes
  within 0.85 of a cloud's radius of its middle (its thin edge is seen through), or either end is
  inside one. A bot on foot (`spot`) and a tank crew (`spot_from_turret`) skip anyone it hides, as
  they skip someone lying in a crop. Within `CLOSE_IN` they find them anyway. A bot that was watching
  someone loses them when the smoke comes between, and goes to look where they were.

Nothing new crosses the wire but the projectile kind and the button: a canister at rest sends no
update, so a screen costs no bandwidth while it stands.

## On the client (`client/src/render/smokescreen.ts`)

`SmokeScreens` keeps each listed canister's cloud stocked with puffs, in a pool of its own (1536 puffs)
so a screen never starves the explosions' smoke:

- In the air a canister trails a thin wisp, and a white ribbon marks its arc (`trails.ts`).
- At rest it adds 4 puffs a second, each living 7-10 s, born across 0.6 of the cloud's radius,
  0.8 of the radius wide and growing to 1.4 of it, at 0.65 opacity, holding it through the first half
  of their life (`hold`). About 35 stand in a cloud at once.
- The cloud's size and height follow `smokeCloud(age)`, the same curve as the server's
  `smoke_cloud`, with the age counted from when the canister was first seen. One first seen already
  at rest (it was thrown before it came into view) counts as grown and is stocked at once.
- When the canister goes out its puffs live on and thin away over their last few seconds.
- The puffs carry no wind, so the screen the bots respect is the one drawn.
- The pool draws in a fixed order (`stableOrder`). The engine's live list is built by atomic appends
  on the GPU, so its order changes from frame to frame. Big, opaque puffs of slightly different shades,
  blended in a new order each frame, made the screen shimmer: two renders of the same frozen frame
  differed by 3-8 levels over a fifth of the cloud. Drawn slot by slot (a puff keeps its slot all its
  life) they hold still, and the difference is down to that of a frame without smoke.
- A puff's noisy edge reaches past its quad's sides, where it was cut off straight. Small puffs hid
  it; a screen's 10 m puffs showed their billboards. Every puff is now thinned to nothing just inside
  its quad (`square` in `particles.wgsl.ts`), so the screen's sides and top billow.

The seat hint and the key list name X; `VehicleDef.smoke` (from `Fire::Salvo` in the shared table)
says which kinds have dischargers.

## Cost

Measured with `node client/scripts/gpu-bench.mjs --views forest --parts smokescreen,insmoke`, at
Retina size on a 3.5 ms frame:

| What | Cost |
|---|---|
| A salvo's screen standing full 25 m ahead (`smokescreen`) | 0.5-0.6 ms |
| The camera inside a cloud (`insmoke`) | 0.1-0.2 ms (1.0 ms before puffs that fill the screen were skipped) |
| A volley of five cannon shots, for scale (`gunsmoke`) | 0.2-0.4 ms |

[GPU-PERFORMANCE.md](GPU-PERFORMANCE.md#smoke) has how it got there.

## Tests

- `gunnery/tests.rs`: `a_tank_gunner_pops_a_fan_of_smoke_canisters_ahead_of_the_turret`,
  `the_dischargers_hold_two_salvos_then_the_crew_reloads_them`,
  `smoke_canisters_go_out_after_their_time_and_hurt_nobody`,
  `a_strv_driver_throws_smoke_along_the_hull`.
- `bots/tests.rs`: `a_smoke_cloud_blooms_stands_full_and_thins_away`,
  `a_bot_loses_someone_behind_smoke`, `a_bot_sees_them_again_once_the_smoke_clears`.
- `smokescreen.spec.ts` (the client's cloud follows the server's), and `presenters.spec.ts` (a
  canister's cloud is fed each frame and left to thin when it goes).

## Not yet

- Bots never throw smoke themselves, and a tank crew does not back away behind its own.
- The HUD does not count the salvos left: the mount is hidden from the snapshot.
- The dischargers are not modelled on the turrets.
- Smoke does not drift with the wind.
