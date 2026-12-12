# Scopes on the Quest

On the headset the sniper rifle and the AK5 are aimed through their own sights: a lens on the gun
shows the world along the barrel, larger, with a crosshair over it, and the world round the lens
stays life-size. The sniper's scope magnifies four times and the AK5's red dot twice. A shot from a
gun held in the hands goes where its barrel points, with no spread.

The browser is unchanged: its scope is still the whole view narrowed (`SCOPE_FOV`).

## Shots from the hands are true

A headset sends where its gun's muzzle is and the way its barrel points (`aim`,
[NETWORKING.md](NETWORKING.md)), and the server fires along that (`held_barrel` in
`mechanics/combat.rs`). Such a shot is no longer scattered at all (`combat::aim`): not from the hip,
not as held fire blooms, not in one arm. The hands that hold the gun are the player's own and are
unsteady enough. A shotgun's pellets still spread round the barrel's line, and a player who aims by
their look (the browser, or a headset with no gun tracked) is scattered as before.

The barrel's heading and climb are sent in tenths of a milliradian (`quant::to_tenth_mrad`,
protocol 122). In whole milliradians the shot could be 20 cm from the crosshair at 400 m.

A round still flies as a bullet: 280 m/s, dropping under a quarter of gravity, about 0.3 m at 100 m
and 1.3 m at 200 m.

## The scope in the hand

`crates/quest/src/scope.rs` has a `Sight` for each gun that has one:

| Gun | Lens | Magnifies | Zeroed at | Crosshair |
|---|---|---|---|---|
| Sniper rifle | the eyepiece, 0.94 m behind the muzzle and 9 cm over the barrel, 37 mm in radius | 4x | 100 m | two hair lines, three posts, and a mark under the middle for 200, 300 and 400 m |
| AK5 | the back of its red dot, 0.635 m behind the muzzle and 8.5 cm over, 25 mm in radius | 2x | 50 m | a red dot |
| Carl Gustaf | the back of the sight on its left, 0.37 m behind the muzzle, 5 cm over and 11.5 cm to the left, 28 mm in radius | 2x | 100 m | a red dot |

The sights are modelled wider than the real ones (`build_character.py`), the sniper's eyepiece and
the AK5's red dot half as wide again, since an eye in a headset has to find them; the AK5's rear
sight is low, under its red dot's glass, and the Carl Gustaf's sight is a tube. The crosshair's lines
are a tenth of a millimetre wide (`HAIR`), about a pixel of the headset's. A rocket flies straight,
so the Carl Gustaf's dot is only turned in from its side of the tube to where the rocket is at 100 m.

The places are measured from the `muzzle_<gun>` joint as `build_character.py` models the guns; a
test holds each lens to the end of its gun's tube in `player.glb`.

- **The lens is always there** on a gun that has one, as dark glass. While an eye is 2 to 50 cm
  behind it and near its line (`Sight::through`), it shows the scope's picture and its crosshair,
  and the app holds `BUTTON_ALT`, which slows the walk as aiming does. The picture is one for both
  eyes, of the eye nearer the scope's line.
- **The magnification is true.** The picture spans the angle the lens spans at the eye, divided by
  the magnification, so a thing in the lens is four times (or twice) its size beside the lens
  however far back the eye is. An eye further back sees less of the world in it, as through a
  real scope.
- **The camera is at the muzzle**, 5 cm ahead of it and on the scope's line, so nothing of the gun
  is in its picture.
- **The crosshair is zeroed.** A round leaves the muzzle under the scope and then drops, so the
  camera's line is tipped down from the barrel's (`Sight::tip`, 4 mrad on the sniper) to meet the
  round at the zero. Nearer than that the round lands a few centimetres over the crosshair's
  middle; further it lands under it, where the sniper's marks are.

## The pass

The engine draws what a scope sees in a pass of its own (`passes::scope_pass`), between the shadow
map and the eyes' pass, only in a frame whose `Scene::scope` is set:

- **One view, 512 pixels square** (`SCOPE_SIZE`), at two samples a pixel resolved in the tile into a
  picture that is stored and read on the lens in the eyes' pass. A quarter of a megapixel is a
  fortieth of the eyes'.
- **The same shaders, a second set of pipelines** (`Looks`): a pipeline is made for one pass, and
  the scope's has one view where the eyes' has two. Everything the eyes see of the world is in it
  but the panels and what is laid over the view.
- **Its own view of the frame**: a second uniform and descriptor set a frame in flight, the eyes'
  but for the camera.
- **Its own lists** (`SCOPED`): `cull` tests everything against the scope's view as well, and
  writes a second list of each kind. Level of detail there goes by distance divided by the
  magnification, so a tree or a soldier 200 m off is drawn through the sniper's scope as one 50 m
  off is to the eye.
- **The lens** is a round `Line` of a panel whose fill is `hud::Fill::Scope` (`Sheet::lens`), hung
  at the back of the sight. `hud_fs` shows the picture across it, darker towards its rim, and dark
  glass in a frame with no scope. The crosshair is ordinary lines of the same panel.

`cargo run --release -p vkengine --example shot -- --world worlds/<name> --at x,z --scope 4 --out
<png>` holds a lens before the eyes on the Mac, with validation on.

## What it costs

Measured on a Quest 3 in a wood in Umeå (300, -520), 90 Hz, where the frame without a scope is
already at its 9 ms budget (8.5 ms at the largest eyes, 2016×2112):

| | Scope's pass | Its triangles | Eyes while scoped |
|---|---|---|---|
| A grove drawn whole if any of it is in the scope | 1.3 to 1.8 ms | 300,000, as many as the eyes' | 1512×1584, the smallest |
| Each tree tested against the scope's view by itself | 1.0 to 1.3 ms | 95,000 | 1512×1584 to 1763×1847 |

The pass goes by its triangles, as the eyes' binning does, not by its quarter of a megapixel. A grove
is far wider than what a scope sees, so `cull` takes a scope's trees one at a time (`TREE_REACH`).
What is left is mostly ground: a tile's ground is one mesh, drawn whole if any of it is in view.

`Times::scope` and `Stats::scoped` report the pass's GPU time and its triangles, and the headset's
log prints both each second a scope is looked through (`scope 1.21 with 93855 triangles`). The
dynamic resolution counts the pass in the frame's time, so where the frame was at its budget
already the eyes step down a size or two while a scope is up, and back after. Still to try if that
is seen: the picture every other frame, and a smaller picture.

What the second set of pipelines adds to the start has not been measured.

## Limits

- Buildings far off are the shells the streamer chose by where the player stands, not by what the
  scope shows.
- The sun's shadow map ends where it does for the eyes, 50 m out; past that the scope sees the
  far shadows alone.
- The lamps that light the frame are picked for the eyes' view.
- The left hand does not steady the gun: it is aimed by the right controller alone.
- The AT rifle has no lens yet.
