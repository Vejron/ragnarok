# Disc golf

Any world with a disc golf course in OpenStreetMap can be played. Umeå has Bräntbergets Diskgolfbana: 18 holes in the forest, half a kilometre from the spawns. The importer stands a basket where each is mapped and marks every tee. Pick up a disc, throw from a tee, and play it from where it lies until it is in the chains.

## Playing

- **Discs.** There are two: the **Driver disc** (item 16, orange) and the **Putter disc** (item 17, blue). They are hotbar items like any other: lay them out in the editor (`area.json` `items`), or start with them in a loadout. In Umeå a pair lies beside hole 1's tee. A disc is never used up: the one in your hand is the one you throw, every time.
- **Throwing.** A throw is made on golf's swing meter, over the hotbar ([GOLF.md](GOLF.md) has the three clicks in full):
  1. **Press fire and hold it** for the power; you turn side-on and reach back. A full throw takes 1.2 s; held on, it runs into the red, up to 110%, and lets go by itself.
  2. **Let go** to set the power.
  3. **Press fire again as the marker crosses the line.** That is the release:
     - **White** is pure: the disc leaves flat.
     - **Early** it leaves tilted to the left, a **hyzer**, and bends left all the way. **Late** it leaves tilted to the right, an **anhyzer**, and bends right.
     - **Red** (far off, or never pressed) is a mishit, an early release or a griplock: the disc wobbles, with 40% of the power, and drops short.
  - **Aim held** throws it high: over something, at the cost of distance.
  - **Overswinging** goes further, doubles any bend, and sprays the disc a little off line by chance.
- **The arc.** With a disc in hand a ribbon shows where a full, pure throw would fly from where you stand, with a ring where it would come to lie. It is the server's own flight, run in the browser, so trees and slopes are in it. Your throw differs from it by your power and your release.
- **How a disc flies.** It is a wing: the faster it goes the more of its weight the air carries, so it flies flat and far, then drops as it slows. The **driver** leaves at up to 24 m/s and goes about 90 m; thrown hard it turns a little right, and it always fades left at the end, so a pure drive lands some 4 m left of its line. The **putter** leaves at up to 14 m/s, goes about 24 m and flies all but straight. A disc skids a little where it lands and lies still. Off a tree or a wall it drops. In open water it is gone.
- **Where it lies.** The disc stays where it lands, and your next throw is made from there: stand within 2 m of it and throw, with either disc. Throws are counted from the tee until it is in a basket. A throw made anywhere else is a new disc: your old one is taken away, and a hole starts if you stand within 3 m of a tee (otherwise it is a practice throw). You have one disc out at a time.
- **Hitting someone.** A disc that hits someone hurts them by how hard it was going: 35, a revolver round's, at a driver's full speed, and in proportion below, so a putt stings. At 15 m/s or more it also knocks them off their feet ([KNOCKDOWN.md](KNOCKDOWN.md)). The disc drops where it hit them, and hits nobody else on that throw. Your own side is spared, as from any weapon, and you cannot hit yourself.
- **The trees.** Nothing is cleared for the course. The trees within 12 m of a hole's line are solid, so a disc meets their trunks (up to where the crown starts) and the forest is in play.
- **The basket.** A disc into the chains at up to 18 m/s drops into the tray, and one landing in the tray is in all the same. Everyone is told who holed out and, for a disc played from that hole's tee, in how many throws against the par: *"Ada holed out on 7 in 2 throws (par 3): a birdie"*; one throw is *an ace*. Faster than that, the disc goes through the chains, loses most of its speed and falls, and cannot be caught again on that throw. A disc in a basket is taken out after 10 s.
- **The chains** swing and ring when a disc meets them. They are ropes of Rapier's soft bodies, simulated in the browser for the four baskets nearest you, and only for show: the server decides the catch, so every player sees the same result.
- **The disc camera.** After a drive the view follows the disc, closer in than it follows a golf ball. Move, or start another throw, to come back sooner.
- **Finding your disc.** The disc you last threw is a dot of its own colour on the minimap and the phone's map, kept on the map's edge when it is beyond it.
- **Tees.** A grey pad lies on every tee, turned towards its basket, with a marked post at its back corner.

## The course

`osm-import` takes `disc_golf=hole` ways and `disc_golf=tee`, `disc_golf=basket` and `leisure=disc_golf_course` nodes from the world's one OpenStreetMap read (`crates/osm-import/src/osm_disc_golf.rs`; WORLD.md, OpenStreetMap).

- **Holes.** A hole's line runs from a tee to a basket. Each end is the tee or basket mapped within 10 m of it, or a tee or basket of its own where none is. A course often has a long and a short tee, or two baskets, for one hole, each drawn as its own line: lines that share a tee or a basket are one hole, with every tee and basket of theirs. Umeå's 32 lines, 27 tees and 24 baskets come to 18 holes.
- **Numbers and par.** A hole keeps the `ref` and `par` mapped on any of its lines. Holes with no `ref` are numbered as they would be walked: from the course's node to the nearest tee, from that hole's basket to the nearest tee left, and so on (with no course node, from the tee furthest from any basket). Bräntberget has no numbers mapped, so its numbering is this walk's, not the course's signs. A hole with no `par` is a par 3.
- **Baskets.** Each stands in its tile as a tree of kind `TREE_BASKET` (11): solid, as wide as its tray and up to the tray's floor, and never felled. Anything growing within 1.2 m of a basket or 1.5 m of a tee is taken out. `disc_golf=fairway` and `out_of_bounds` are not read.
- **The manifest.** The holes are `Manifest::disc_golf`: `[number, par, tees, baskets]` each, in centimetres. The server counts throws by them, and the client lays the tee pads from them. Holes with no tee or no basket on the world's tiles are left out.

## How it works

- **Flight** is `crates/shared/src/disc_golf.rs`: `release` (the throw out of the hand), `step` (lift by the square of the speed along the ground, drag, the turn and the fade, the skid and the rest, and falling off what it meets), `path` (the whole flight, for the arc) and `chains_meet` (a step through the drum between a basket's tray and its band). The world is a ray cast handed in, so the server steps discs with it (`projectiles::Glides`, `step_gliding`) and the client's WASM draws the arc with it (`ClientSim::discPath`).
- **The mechanic** is `crates/server/src/mechanics/disc_golf.rs`. `throw` is called by `Combat`'s item use when the meter strikes, as `golf::swing` is, and both use the same meter (`Hands::golf`). The disc is a projectile (`PROJECTILE_DISC_DRIVER` 15, `PROJECTILE_DISC_PUTTER` 16) with a `Card`: its hole, its throws, where it was a tick ago, and whether the chains have let it through. `DiscGolf::on_tick` sees who each disc hit on its way (`hit`: `life::first_hurtbox_hit` along the tick's step, then `damage_entity` as `WEAPON_DISC` and `Physics::knock_down`) and catches discs, and a leaver's disc goes with them.
- **Shot events.** `WEAPON_DISC` (38): `shooter` threw, from `x, y, z`, along `yaw` and `dip`. `WEAPON_BASKET` (39): a disc met the chains whose middle is at `x, y, z`, flying along `yaw` and `dip`, caught or not.
- **The client.** `render/disc.ts` builds the disc and works out its tilt from how its velocity turns (nothing but its place and velocity is replicated). `render/baskets.ts` draws baskets and tees. `sim/chains.ts` chooses which baskets' chains are simulated and what strikes them; `crates/sim/src/chains.rs` is their physics, a small Rapier world of its own as the ragdolls have; `render/chains.ts` draws the links, writing them only in a frame where something moved.
- **Animation.** The character model has a `disc_throw` clip (`disc_throw` in `tools/character/build_character.py`): a backhand, side-on with the right shoulder to the target, on the golf swing's phases, so the client scrubs it the same way: the reach back by the power, the pull to the release on the strike. The disc hangs on the right hand and leaves it at the release. Another player's throw is played from the top, on `WEAPON_DISC`.

## Tuning

The numbers are the `DISC_*` and `BASKET_*` constants in `crates/shared/src/consts.rs`. Run `npm run gen:consts` in `client` after changing one. The flight's are measured by the tests in `crates/shared/src/disc_golf/tests.rs` (how far a drive and a putt go, how far a hyzer bends), which print what they measure with `--nocapture`.

Protocol 106, world 47.
