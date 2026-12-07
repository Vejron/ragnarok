# Vehicles XXXIV: the Anvil

The Anvil (`KIND_ANVIL`, 60) is a two-seat space bomber: the Ion's heavy partner, in the role of the bombers of the arcade space games. It is our own design, long and narrow, about 13 m from nose to nozzles. Its armoured, faceted head carries the pilot under a glazed canopy and two torpedo tubes under its nose. The pilot's two blasters stick out of the nose side by side. Behind the canopy a gunner sits in a low dome, working twin blasters that turn all the way round. An enclosed, ribbed spine runs aft from the head to the reactor block. A crossbar swept back 15° over the spine's middle carries two long, faceted engine nacelles with rounded noses alongside it, and it stands on the nacelles when landed. It flies as the Ion does, only slower and heavier, and its torpedoes are slow and go through any armour: about ten of them leave a Titan badly hurt. The map editor places it (icon ◆), and nothing else does.

## Flying it

The Anvil flies with the Ion's `Lift::Fighter` ([VEHICLES-XXXIII.md](VEHICLES-XXXIII.md#flying-it)), with its own `Fighter` tuning in `crates/shared/src/vehicles/anvil.rs`. The controls are the Ion's, and right mouse fires a torpedo.

| | Anvil | Ion |
|---|---|---|
| Top speed | 50 m/s | 70 m/s |
| Strafe, climb | 10, 9 m/s | 16, 14 m/s |
| Hardest push | 18 m/s² | 30 m/s² |
| Throttle, shut to open | 3 s | 2 s |
| Pitch and yaw rate | 1.1 rad/s | 2.0 rad/s |
| Health | 160 | 80 |

- **The grip** (`ANVIL_GRIP`, 1.5) is close to the Ion's. With much less it cannot follow the sink it plans as it comes down, and it lands harder than its belly takes.
- **Landing.** It settles onto the undersides of its nacelles, so the hull's middle stands `ANVIL_POD_HALF[1]` (0.65 m) over the ground.
- **A nacelle shot off.** Each half of the crossbar with its nacelle is a wing that can be shot off (`Part::WingLeft` / `WingRight`, 120 each, [SHOT-OFF.md](SHOT-OFF.md)). It tumbles to the ground with one gone, as the Ion does with a wing. The constants keep the names `ANVIL_POD_*` for the nacelles and `ANVIL_STUB_*` for the crossbar's halves.

## The blasters

- **The pilot's.** Two blasters side by side in the nose (`ANVIL_GUN_PIVOTS`), which stay on when a nacelle is shot off. They fire green bolts (`ion::BOLT`, `WEAPON_BLASTER`) in turn, toed in to cross 90 m ahead (`Aim::Converge`). Ten a second between them; held down, they jam after about six seconds.
- **The gunner's.** The dome behind the canopy (`ANVIL_TURRET_PIVOT`) turns all the way round and lifts its barrels from level up to 1.3 rad, never below level so it clears the nacelles. It fires the same bolts, ten a second (`Show::Turret`, seat 1). It keeps 0.4 rad either side of the nose clear (`Need::Clear`), so it never fires over the pilot's canopy.
- **On the client.** `PlaneModel` now takes `blasters` and `ringLength` in its `PlaneLook`:
  - with `blasters`, its forward guns and its ring gun both draw green bolts with a green flash and the zap, where the Ion's alone did before;
  - `ringLength` is the ring gun's barrel length (the triplane's when left out).

## Torpedoes

The pilot's torpedoes leave the two tubes under the nose in turn (`ANVIL_TORPEDO_PIVOTS`), one a second at most, on right mouse (`BUTTON_ALT`; jump and run are already climb and sink).
- **How many.** It carries eight (`ANVIL_TORPEDOES`), and one comes back every 15 s while there is room for it (`Refill::Regrow`).
- **The HUD.** The torpedoes left show as pips over the guns' heat (the kind's `ride.rack` sets how many pips; four elsewhere). The pilot's key line says how many are left.
- **On a touch screen** they have a TORP button.

**The torpedo** is a new projectile, `PROJECTILE_TORPEDO` (18). A mount now names the kind of rocket it fires (`Fire::Rocket { kind, .. }`); the helicopter's pods fire `PROJECTILE_ROCKET` as before.
- **Its flight.**
  - It leaves its tube at 15 m/s plus the Anvil's own speed along it.
  - It speeds up at 25 m/s² to 55 m/s (`TORPEDO_ACCEL`, `TORPEDO_MAX_SPEED`), a third of a rocket's top speed.
  - It flies straight without falling, and bursts on its own after 12 s, about 600 m out.
  - It is slow enough that a quick target can get out of its way. It is meant for big, slow things: Titans, tanks, buildings.
- **Its burst** (`WEAPON_TORPEDO`, 41): 350 at its middle and 4 m across, with a shell's fireball and a bomb's bang.
- **Through armour.** It goes off as a shaped charge (`Shaped`) through 300 mm (`TORPEDO_PEN_MM`), so it never glances off. What reaches the hull is what it had to spare over the plate, as for the Carl Gustaf ([ARMOR.md](ARMOR.md)).
- **Inside.** Its jet is narrow: it burns through what is in its path, but throws no fan of fragments off the plate. `Entry::spall` is false for it alone (`projectiles::spalls`).

| Target | What torpedoes do |
|---|---|
| Titan, through its chest (90 mm) | About 20 hp a hit of its 255: ten leave it at 55, and the 13th wrecks it. Its engine, behind its chest, lasts four and is shot out by the fifth, which fells it |
| Tank, through its front | Wrecked by one or two |

## The model

`tools/vehicles/build_anvil.py` builds `client/public/models/anvil.glb`, about 1,620 triangles:

```sh
/Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_anvil.py -- --preview <dir>
```

- **The head** is a slab between a flat underside and a chamfered top that slopes down to the nose, with a plinth for the dome. It is 2 m across, wider than the hull box. The pilot's blasters (`gun_L`, `gun_R`, children of `hull`) run along the nose's flanks and out past its tip, and the torpedo tubes sit under it.
- **The spine** is a closed box with a ridge along its top and metal ribs round it, ending in a reactor block with a dark vent. The crossbar's middle runs through it, and its halves sweep back 15° from it to the nacelles.
- **The canopy** is a dark glass block with a thin metal frame. The model is one-sided, so from the pilot's seat the glass vanishes and only its frame shows.
- **The crossbar's halves and the nacelles** are `wing_L` and `wing_R`. Each nacelle is a twelve-sided drum with a rounded nose (a quarter ellipse in four steps), three metal bands, a fin along its top and a narrowing nozzle. It has an edge underneath to stand on. The nozzles glow blue-white while someone flies it (`render/anvil.ts`).
- **The dome** is `turret`, and its barrels `gun`. The barrels' mantlet is painted, so the loader keeps `gun` as a node rather than merging it into the dome.

## What rounds meet

- **The hull box** is 1.6 × 1.1 × 12 m, the head and spine: the physics, about 6 t.
- **The nacelles and the crossbar's halves** are `Role::Wings`: it stands on the nacelles. A box can't be turned, so each half's box (`ANVIL_STUB_*`) sits a little aft and is deep enough to take in the sweep.
- **Rounds** meet only its outline (`Role::Hit`): the head, the narrower spine, the canopy, the dome, the crossbar's halves and the nacelles. A round passes between the hull and a nacelle, over the crossbar.
- **Armour.** It is covered in 3 mm of alloy (`ALLOY`), as the Ion is. Inside are the reactor at the spine's back, the fuel under the turret and both crew.

## Tests

- **`crates/sim/src/vehicle/tests.rs`:**
  - it hovers and reaches its top speed, slower than an Ion;
  - it turns more slowly than an Ion, and still comes round to the look;
  - it settles gently and level onto its nacelles;
  - one that loses a nacelle tumbles and falls.
- **`crates/server/src/mechanics/gunnery/tests.rs`:**
  - `an_anvils_torpedo_leaves_slowly_and_speeds_up_to_a_third_of_a_rockets_speed_then_bursts_on_what_it_meets`
  - `an_anvil_carries_eight_torpedoes_fires_them_a_second_apart_and_one_comes_back_at_a_time`
  - `an_anvils_gunner_turns_the_blasters_all_the_way_round_and_fires_bolts_but_not_over_the_canopy`
- **`crates/server/src/mechanics/armor/tests.rs`:**
  - `ten_torpedoes_on_a_titans_chest_leave_it_badly_hurt_its_engine_lasting_four_and_a_few_more_wreck_it`
  - `a_torpedo_wrecks_a_tank_in_a_hit_or_two_even_through_its_front`
  - `rounds_meet_an_anvils_hull_nacelles_and_turret_and_pass_between_its_nacelles_and_hull`
  - All three fire torpedoes through `torpedo_hits`.
- **`client/src/__tests__/anvil.spec.ts`:** the model's muzzles and toe-in, its dome and barrels against the server's pivot, its guns side by side in the nose, its budget, its stance and its glow; the seats, the rack, the torpedo hint and the TORP button.

## Protocol

Protocol 117 adds `KIND_ANVIL`, `PROJECTILE_TORPEDO` and `WEAPON_TORPEDO`. Nothing on the wire changed shape.
