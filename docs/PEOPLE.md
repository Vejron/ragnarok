# People

Everyone on foot is drawn from one model, `client/public/models/player.glb`: twelve bodies of men and
women on one skeleton, sharing every clip and every gun. Both clients pose them by the same Rust,
`crates/client-core/src/figure` (the gait, the turns, the runtime layer, the far poses and the
ragdolls), and draw them in their own renderers. The ape is the one body that is not in this file
([APE.md](APE.md)); the deer and stags are drawn by their herds ([below](#herds)).

What a soldier can do and what happens to them (hit zones, knockdown, swimming, ghosts, first person)
is [SOLDIER.md](SOLDIER.md). This doc is how they look and move.

## Where things are

| Path | What |
|---|---|
| `tools/character/mpfb_bodies.py` | Makes the men and women with MPFB 2 (MakeHuman), dressed for each look, into `.cache/characters/mpfb/people.blend` |
| `tools/character/people.py` | Reads that file, fits every body onto the game's skeleton, weights, textures and dresses it (`BODIES`, `STUMP_CUTS`, `LODS`) |
| `tools/character/uniform.py` | The soldiers' uniform: made on the soldier's body, laid out, drawn and baked ([below](#the-soldiers-uniform)) |
| `tools/character/build_character.py` | The whole build: the source rig and its clips posed in code, the guns, the retargeting, the export |
| `tools/character/dummy.py` | The game's skeleton (`PARENT`), its bone names and order |
| `crates/looks/src/figure.rs` | One table for both clients: who wears which body, skin tones, colours, held weapons, paces, gait tuning, seat and lying offsets, detail levels |
| `crates/rig` | The skeleton and clips read from the `.glb`, mixed by the animator's rules (`Mix`) |
| `crates/client-core/src/figure/` | The gait (`gait.rs`), its turns (`turns.rs`), the runtime layer (`ik.rs`), the far poses (`far.rs`) and the ragdolls (`ragdoll.rs`, over `crates/sim/src/ragdoll.rs`) |
| `crates/sim-wasm/src/people.rs` | The browser's door to all of the above (`People`) |
| `client/src/render/character.ts`, `people.ts`, `far.ts` | The browser's `Character`, `Crowd` and `FarCrowd` |
| `crates/quest/src/figures.rs`, `models.rs`, `gibs.rs` | The Quest's figures, the file's bodies and skins, lost limbs |

## The bodies

`people.BODIES` lists the twelve, each drawn as `body_<name>`:

| Look (`looks::figure`) | Kind | Bodies (one picked by id) | Wears |
|---|---|---|---|
| `SOLDIER` | soldiers, bots | `soldier_man` | [The uniform](#the-soldiers-uniform): a coat in the player's colour, and a helmet with a band of its cloth |
| `COMMANDER` | `KIND_COMMANDER`, an army's officer | `commander_man` | The same uniform, with a peaked cap of the coat's cloth |
| `OFFICER` | `KIND_OFFICER`, the police | `officer_man`, `officer_woman` | A navy uniform and peaked cap, a yellow high-visibility vest with grey reflective bands |
| `MEDIC` | `KIND_MEDIC` | `medic_man`, `medic_woman` | A green uniform, a green-yellow high-visibility vest with bands and a white cross on the back |
| `CIVILIAN` | `KIND_CIVILIAN`, zombies | `civilian_tee`, `_jacket`, `_shirt`, `_blouse`, `_sport`, `_jeans` | Their own clothes, the top tinted per person from `CIVILIAN_TOPS`; a zombie wears one in rags |

Both clients pick the same way from `looks::figure`: the body (`body`), the skin tone (`tone`, one of
`TONES`: light, medium, dark) and the colour tinted onto the outfit (`top`) all come from the entity's
id through `pick`, so a person looks the same every time and to everyone. The browser's `pick` is held
to `PICK_CASES`. The browser chooses the look in `lookOf` (`render/character.ts`); the Quest in
`quest/src/models.rs`.

### How a body is made

`mpfb_bodies.py` is the only script that needs MPFB (the Blender extension, and MakeHuman's CC0
system assets unzipped into its data directory). For each look in its `LOOKS` it makes a man or a
woman of middling build near 1.70 m on MPFB's low-poly proxy, fits the clothes, eyes and hair, cuts
away what the clothes hide, and saves it all, skins of every tone included, as plain Blender data. The
build then needs no MPFB.

`people.build` then, for each look:

- **Stands it in the T-pose** the clips are retargeted by (`STRAIGHT`): arms out level, legs straight.
  The woman is fitted onto the man's joints (`REFERENCE`, `soldier_man`), each bone moved, turned and
  stretched to his, so every body shares one skeleton and every clip.
- **Weights it to the game's 40 bones** (`WEIGHTS`), folding MPFB's 53 onto them, at most four to a
  vertex (`INFLUENCES`), as both clients skin. The weights stay smooth, so a body bends at its joints.
- **Closes the fan of its fingers.** MakeHuman's hand rests with them spread; each is turned most of the way in beside
  the middle one (`FINGERS_TOGETHER`), so the four bend side by side. A hand has three joints for them, from the
  knuckles out (`palm_*`, `fingers_*`, `tips_*`), and two for the thumb (`thumb_*`, `thumb2_*`).
- **Textures it**: the skin by its tone (`skin_<tone>_<sex>`, put on per person by the client), the
  rest from one atlas (`ATLAS`): clothes in greys under their vertex colours (`CLOTHES`), shoes, hair and
  eyes in their own colours. Logos printed on MakeHuman's clothes are painted out (`LOGOS`). Each
  suit's ambient-occlusion map (`ao_<item>`) is baked into its picture before it is greyed
  (`OCCLUSION`), shading the armpits, collars and the edges of one layer over another. Only the
  soldiers' uniform has a normal map.
- **Dresses it**: a soldier and an army officer, who is made from the soldier's look (`BORROWS`), in the
  uniform, with the skin and hair it hides taken away (`bare`). A police officer's cap is lofted over the
  head. The high-visibility vests are not geometry: the shirt carries a pattern in its picture's alpha (`VEST`:
  the vest, the cross, the bands) and a role mark in its vertex colours' alpha (`ROLE`), and both
  clients' shaders paint the role's vest colours there (`Material.vests` and `standard.wgsl.ts` in the
  browser, `bodies.slang` on the Quest).

People stand 1.70 m tall, as the capsule a soldier moves with. The skeleton is `dummy.PARENT`, the bone
names the browser, the ragdoll, the gibs and the Quest find bones by.

### The soldiers' uniform

A coat to the middle of the thigh with lace on its edges, two belts crossed over it, a webbing belt with six
pouches, olive trousers bloused over gaiters, and a brimmed helmet with a band knotted behind. The coat says whose
side one is on from as far off as they are seen, so it is the one part in the side's colour. `uniform.py` makes it:

- **Its shape** is MakeHuman's suit and shoes, cut at the belt and under the knee, shaped (`shaped`) and thinned,
  and a few solids built to the body as measured (`Piece`, `sheet`, `dome`): the skirt, open in front and weighted
  from the hips to each thigh so it follows the legs, its lining (both clients cull back faces), collar, belt,
  pouches, gaiters, helmet and cap. Only what is seen from its edge is a solid. A soldier is about 6,000 triangles.
- **Everything finer is baked**, once, by the vehicles' baker ([VEHICLES.md](VEHICLES.md#baked-surfaces)): lace,
  crossed belts, buttons, cuffs, seams, pockets, flaps and straps (`Drawn`'s `draw_<piece>`, each its relief and its
  colour together), over the folds of MakeHuman's own normal maps (`Folded`). It gives `player.normal.ktx2` and
  `player.surface.ktx2` (the normal map, and the ambient occlusion and roughness), and a picture of the colours in
  `player.glb`. Seams and part of the shade are in the colours too, for the Quest, which does not draw the relief.
- **Its coat is dyed by the clients** (`dyed` in `standard.wgsl.ts` and `bodies.slang`) where the vertex colours'
  alpha has the uniform's mark (`uniform.MARK`, 0.75). The picture's alpha says what (`DYE`): 1 the coat, 0.6 a cuff,
  0.2 what is painted as it is. A blue coat has yellow lace, belts and whole cuffs (`COAT_YELLOW`), any other has
  white lace, bone belts and cuffs of its own cloth.
- **The dye** is the player's colour (`looks::figure::coat`), but for the two sides' colours in a battle, whose cloth
  is a scarlet and a royal blue (`COATS`): the coral and the bright blue themselves are for the maps and the bars. In
  a battle the server gives everyone their side's colour; elsewhere each coat is the colour its player picked.

### Materials

Four, of which a body has three, so up to three draws, each a character's own copy:

- `outfit`: greys tinted per person: a civilian's top, rags (`ZOMBIE_RAGS`) on a zombie.
- `uniform`: a soldier's and an army officer's clothes and headgear, dyed as above and drawn with the baked surface.
- `gear`: the final colours, dulled on a zombie (`ZOMBIE_DIRT`).
- `skin`: the person's skin texture, tinted grey-green on a zombie (`ZOMBIE_SKIN`).

A hit's flash whitens them all for `HIT_FLASH` (0.14 s).

### Lost limbs and the head

They come off only as someone dies ([SOLDIER.md](SOLDIER.md#coming-apart)). Each place is a bone of its own (`stump_<bone>`, `people.STUMP_CUTS`),
resting shrunk to nothing. An arm comes off just below the shoulder (`ARM_STUB`, 0.35 of the upper
arm), a leg through the middle of the thigh (`LEG_STUB`), the head with its neck at the chest. Once a
limb is lost the client squashes the cut bone to the stub's length, folds what hung below into its end
and grows the end bone (`client_core::figure::turns` for the browser, `gibs::fold` on the Quest). The
piece thrown off is cut out of the mesh as it was bound, with its own end (`splitLimbs` in
`render/gibs.ts`, `gibs::cut` on the Quest).

### Coarser copies

Each body also comes as `body_<name>_lod1` and `_lod2` (`people.LODS`: at most 1,500 and 400
vertices). `looks::figure::LEVELS` says where they are drawn: from 60 m and 120 m in the browser,
dithered in over 6 and 10 m, and from 25 m and 70 m on the Quest, which switches at once. The browser
takes them out of the model and gives them to the far crowd (`coarsen` in `character.ts`).

### Adding a body or a look

1. Add the look to `LOOKS` in `mpfb_bodies.py` and run it, then add the body to `people.BODIES` (and its
   colours to `CLOTHES`, or its kind to `UNIFORMED`).
2. Add the body to the look's list in `looks::figure` (`SOLDIER`, `OFFICER`, `MEDIC`, `CIVILIAN`), and
   to `WOMEN` if it is a woman's, then run `UPDATE_PARITY=1 cargo test -p looks`, which writes it into
   `looks.generated.json` for the browser (`PERSON.people`); the Quest reads it as it is.
3. Rebuild, and look at `--preview DIR --only <body>`.

## Building the model

```sh
Blender -b -P tools/character/mpfb_bodies.py          # only when the bodies change
Blender -b -P tools/character/build_character.py [-- --out x.glb --preview DIR --only soldier --strip walk_fwd --zoom --gun sniper --plain --keep DIR]
```

It writes `player.glb` and the uniform's two pictures beside it. `--plain` leaves out the uniform's bake, for a look at
a shape or a clip (its colours are then in its vertices, so the file is not for the game), and `--keep DIR` leaves the
bake's pictures there as PNGs.

The build also needs Quaternius' Universal Animation Library 1 and 2, the free Standard tier (CC0).
itch.io will not hand them to a script, so download both zips by hand from
[UAL 1](https://quaternius.itch.io/universal-animation-library) and
[UAL 2](https://quaternius.itch.io/universal-animation-library-2) into `.cache/characters/ual/`, named
as itch.io names them. `library.py` reads the clips straight out of the zips.

It also needs Mixamo's clips (Adobe; free to use in a game, not to hand out on their own), which
`mixamo.py` lists. Mixamo will not hand them to a script either: signed in at
[mixamo.com](https://www.mixamo.com), on X Bot, download as FBX Binary, 30 frames a second, T-pose, no
keyframe reduction, and unzip into `.cache/characters/mixamo/`:

| Folder | What |
|---|---|
| `rifle/` | The Rifle 8-Way Locomotion Pack |
| `locomotion/` | The Locomotion Pack (unarmed) |
| `unarmed/` | Unarmed Run Back, downloaded on its own, Without Skin |
| `single/` | Clips downloaded on their own, Without Skin, named in lower case: Getting Up (*Standing From A Lying Prone*) and Falling (*Falling In The Air Idle*) |

`build_character.py` runs in three stages:

1. **The source rig**: the game's own rig with its clips posed in code (the animate-soldier skill has
   how). Its body (`bodies.py`) is not exported; it settles the lying clips on the ground.
2. **The people** (`people.py`, above).
3. **The clips onto the people** (`retarget.py`), below. Only the people, their skeleton and the guns
   are exported.

### Retargeting

- Every source clip is moved onto the people's skeleton. A bone turns as its source turns away from a
  pose both rigs share (the T-pose). The hips move as the source's, scaled by leg length.
- Where the hands hold something, the arms are solved onto where the source's hands are, scaled by arm
  length, so guns stay in both hands. What is held sits `GRIP_AHEAD` (3 cm) further out in front of the chest
  than the source holds it.
- The fingers bend at three joints and the thumb at two where the source bends each once: `CURL_SPLIT` gives each
  joint's share of the curl, so the hand closes into a fist.
- The guns are made where the source's hand holds them and moved with the wrist onto the people's `gun` joint, with
  their muzzle bones. It hangs on the right hand and lies where the hand does until a
  [hold](#how-each-weapon-is-held) says where the weapon is in it.

### The clips from Mixamo and the animation library

Standing, stepping, jumping, getting up off the belly and the freefall are Mixamo's motion
capture (`FROM_MIXAMO`), the rifle pack's legs under every stance so that every way steps alike:

| Ours | Mixamo's | Notes |
|---|---|---|
| `idle`, `crouch_idle` | `idle`, `idle crouching` | The empty-handed `free_idle` is the unarmed pack's |
| `walk_<way>` (the game's 4 m/s walk) | `run <way>` | Eight ways: `fwd`, `fwd_right`, `right`, `back_right`, `back`, `back_left`, `left`, `fwd_left` |
| `run_<way>` | `sprint <way>` | |
| `crouch_<way>` | `walk crouching <way>` | |
| `jump_start`, `jump_air`, `jump_fall`, `jump_land` | `jump up`, `jump loop`, `jump down` | Sliced: springing off without the wind-up, hanging, reaching for the ground, sinking into the landing |
| `getup_front` | `getting up`, frames 40 to 150 | Played once, from pushing up to standing; fitted so it stands where ours does |
| `freefall` | `falling` | A skydiver's box, fitted so the hips are where ours are |

The packs keep their root motion; the build takes the hips' travel away as it samples them, so they step
on the spot, and the travel is the stride's pace. The capture stalls for a frame here and there and
flicks the feet at toe-off, which shows as a jerk at every step in a slow stride, so every looping clip
is smoothed round its cycle as it is read (`mixamo.smooth_loop`), harder for the crouch and the idles
than for the jog and sprint, and eased between its frames rather than joined in straight lines. Every stride is turned so the left foot is halfway
through being down halfway through it (`left_foot_planted`). With something held, Mixamo's hips and legs
carry the stance's own upper body, turned in the world as the stance's clip turns it, so the gun stays
level however far the capture's trunk leans; diagonals and the jump's stages take theirs from the
nearest clip of ours (`upper`). With empty hands the unarmed pack's clip is taken whole where it has one
(standing, the walk ahead, to the sides and back), and elsewhere the rifle pack's legs carry our
empty-handed upper body.

Quaternius' library (`FROM_LIBRARY`) has the rest that is not ours:

| Ours | The library's | Notes |
|---|---|---|
| `zombie_idle`, `zombie_walk` | `Zombie_Idle_Loop`, `Zombie_Walk_Fwd_Loop` | |
| `swim_tread`, `swim_fwd` | `Swim_Idle_Loop`, `Swim_Fwd_Loop` | Fitted so the head rides where ours does (`fit`) |
| `getup_back` | `LayToIdle` | Played once |

Crawling, sliding, sitting, the skis, the zombie's claw and rise, the chute, the hands up and diving stay
ours.

### Fitting clips to the world

- **Swimmers** are moved until the head rides where ours does, out of the water 1.3 m over the origin.
  The build prints how far each moved.
- **`sit` is ours.** The library's sits on a chair with its shins straight down, which put the feet
  through car floors. Ours sits as in a car: knees up, shins slanting forward, the feet flat
  `SIT_FEET_LIFT` (0.24 m) over the origin and `SIT_FEET_AHEAD` (0.6 m) ahead of the hips. The build
  prints where the soles come (`FEET sit`). They clear the floor of every saloon, the jeep, the vans and
  the aircraft; the sports car's back seat, the scanner and the roadster have higher floors, and the
  soles touch or sink into them. `car_out` starts from the same legs.
- **Clips lying on the ground** float over it or sink into it once retargeted, as the people's limbs
  are not the source rig's. The build measures the soldier's posed body and puts them back
  (`on_the_ground`, printed as `GROUND ...`): each crawl is moved as a whole, so the lowest point of its
  cycle touches the ground; getting up and the slide are raised wherever they would go through it. A
  new clip that lies on the ground goes in that list.

### Stances

The clips come in five stances: `rifle` (no prefix), `pistol_`, `hold_`, `shoulder_`, and `free_` for
empty hands. With empty hands the arms hang and swing. Swimming, falling, the chute, the hands up, the get-ups and the
zombie's clips are shared by every stance.

### Previews

`--preview DIR` renders every body standing and in the clips that bend it furthest, a gun in hand;
`--only BODY` keeps to one body. `--strip walk_fwd,zombie_walk` renders those clips at eight phases, from
the side and at three-quarters, for judging a cycle (a crawl or a get-up framed lying down). `--zoom` frames the hands, `--gun sniper,shotgun`
shows the rifle's clips with each gun in turn, and `--preview-source DIR` renders the source rig's own.

### Numbers the clients take from the build

The build prints them; they are copied into `looks::figure`, which the browser reads as `PERSON` from
`looks.generated.json`:

- `SIT_HEAD` and `STAND_HEAD`: the head's middle over the origin in `sit` and `idle` (`HEAD sit`,
  `HEAD idle`). A seated body is placed by its head, so in a car the head is at the window; on a chair
  lift it sits on the seat (`HEAD_OVER_SEAT` in `render/lifts.ts`, from the build's `SEAT sit`).
  `SIT_HEAD_BACK`: seated, the head sits 8 mm behind the origin.
- `LIE_BACK`: lying in `crawl_idle`, how far the hips are ahead of the feet. The model is drawn that far
  back so the hips are over the capsule's centre ([SOLDIER.md](SOLDIER.md#lying-down)).
- `PACES`: the ground speed at which each stride's feet stop sliding: Mixamo's root motion scaled by
  leg length (`SPEED ... (Mixamo's)`, next to how far its feet go while down, a check on the turning
  above; a run's feet are down for less than half of it, so they read slower). An empty-handed clip of
  the unarmed pack's has an entry of its own (`free_walk_back`). The crawl is ours, and keeps a steady
  pull at `PRONE_SPEED` rather than its knees' pace.
- `ZOMBIE_WALK_SPEED` is `SPEED zombie_walk`, and `SWIM.stroke` is `STROKE swim_fwd`.

## Gun handling

### The hold

The arms are posed in `build_character.py` and retargeted onto the people.

- **Hands are turned, not just placed.** Each stance in `STANCES` gives, for each hand, where the palm
  closes on what is held, which way the fingers run and which way the palm faces. `hand_turn` builds
  the hand's turn from those, and `wrist_of` puts the wrist back from the palm (`PALM_REACH`,
  `PALM_DEPTH`), so the fist closes round the grip. Half the hand's twist about the forearm goes to the
  forearm, so the wrist does not wring. The fingers curl by one number a hand and stance (`GRIP_CURL`), and round a
  ski pole, the club or a parachute's toggles into a fist (`FIST`). The arms of `chute` are solved onto the toggles
  (`on_risers`), which are where `CHUTE_GRIP` and the parachute's model have them.
- **The rifle is held at the hip**: the right hand round the pistol grip, the left under the handguard.
  The pistol is held in two hands out in front, the grenade low in the palms, the launcher on the
  shoulder.
- **Both hands stay on the gun.** The people's shoulders are narrower than the source rig's, so the left
  wrist is solved from the right wrist at the source's offset between the hands (`grips()`).
- **A stance is one pose for every gun in it,** so near the camera each weapon's own hold is laid over it.

### How each weapon is held

`tools/character/holds.py` closes both hands on each weapon until the skin touches it. `HOLDS` says roughly where a hand
goes, in the gun's space: where the middle of the palm is, which way the fingers run and which way the palm faces.
The right hand goes round the pistol grip of the AK5, the AT rifle, the Carl Gustaf and the revolver, and under the wrist
of the stock on the sniper, the K98 and the shotgun, its fingers running on from a forearm that comes up from an elbow by
the ribs; the left goes under the fore-end, onto the Carl Gustaf's front
grip, and over the right hand on the revolver. `solve` does the rest on the soldier's own skin against the weapon's
faces:

1. It slides the palm in until it touches, trying a few places along the fingers and a few ways to roll and tip the
   hand.
2. It folds the fingers at their three joints to where they lie nearest all along with nothing in the weapon
   (`GIVE`, 1.5 mm, is how far flesh gives).
3. It swings the thumb across from the other side the same way.

What comes of it is a clip of one frame a weapon, `grip_<name>`: the weapon's place in the right hand (the `gun` joint),
the left hand's place on the weapon (the `grip` joint, on `gun`) and the turns of the fingers and thumbs. A grenade
has the right hand's alone. [The layer](#the-hands-on-the-gun) lays it on. The build prints how near each part of each hand comes
(`HOLD <weapon> <side>: ...`), and holds.py run on its own renders them from four sides in about a minute:

```sh
Blender -b -P tools/character/holds.py -- --preview DIR [--only ak5,k98]
```

A new weapon needs a row in `HOLDS`; a test in `crates/quest/src/figures.rs` measures every weapon's hands in the game's
own pose and fails for one that is not held.

### The guns

The AK5 (drawn as an AR-15 with a low scope), the sniper rifle, the pump shotgun and the revolver are
models from Quaternius' Ultimate Gun Pack, kept as `.obj` files in `tools/character/guns/`.
`tools/character/guns.py` reads them and fits each to the hand (`GUNS`: its scale, where its grip is,
which loose pieces are dropped or added, and which are its scope and its magazine), turned into the
gun space of `tools/character/weapons.py`, which lists every weapon (`WEAPONS`): x the gun's left, -y the muzzle, z up, the grip at the stance's hand. A scope's
pieces are widened by half (`SCOPE_WIDER`), since an eye in a headset has to find them, and its glass at
the eye's end is left out: each client draws the lens there. `python3 tools/character/guns.py` prints
each muzzle and lens, which `WEAPONS` and `looks::sights` are written from. The K98 is not of the pack:
`tools/character/k98.py` makes it from its measurements, in the same space and about as many triangles as the
sniper. The AT rifle and the Carl Gustaf are built from parts (`build_parts`): boxes, tilted boxes, tubes,
rods and blobs.

`tools/vehicles/build_pickups.py` writes the same five guns as `gun_<name>.glb`, which the browser shows
for one lying on the ground (`render/items.ts`).

Every gun has its own muzzle bone (`muzzle_<name>`), so the flash and smoke leave the right barrel. The
bone lies as the gun does (x its left, y back along the barrel, z up), so a scope's lens is placed in
its frame. The AK5, sniper, K98 and AT rifle each have their magazine as a mesh of its own (`weapon_<name>_mag`) and a loose
copy bound to the left hand (`mag_<name>`). The rifles share a magazine well (`MAG_WELL`), so one reload
clip serves them all. `looks::figure::WEAPONS` says which mesh each item shows in the hand.

### Overlays

Two kinds of clip move only the upper body (`UPPER_BODY`, `OVERLAYS`):

- `aim`, `pistol_aim` and `shoulder_aim`: the item up at the eye.
- `reload`, `reload_shell` and `pistol_reload`: the reloads.

The build strips every other track from them, and again from the exported file, since Blender writes
every bone's tracks into every clip (`gltf_prune.prune(only=...)`); left in, an overlay's standing legs
held a walk's legs nearly still. The animator lays them over whatever the legs do: an action with
`layer: 'over'` is not summed with the others but takes the bones it drives its weight's share of the
way to its own pose (`rig::Mix`). So a soldier walks, crouches or strafes with the gun up, or reloads
on the run.

The legs' clips turn the hips their own way (the rifle's idle stands bladed, a crouch leans forward),
which pointed the aimed gun off. So as far as an overlay is in, the pelvis is turned back over the hips'
rest (`turns::square`, the gait's `Op::Square`), and the aimed gun points the same way whatever the legs do.

### Aiming

While aim is held with a gun in hand, the gun comes up to the eye (`AIM` in the build): the rifle's
butt into the right shoulder with the sight line at the right eye, the right elbow hanging by the ribs,
under the crosshair of the view over the shoulder, the trunk bladed about 0.4 rad and the head down on the
stock; the revolver out at arm's length; the launcher's sight to the eye.

It comes up at `RAISE_RATE` and goes down at `LOWER_RATE` (`gait.rs`). A shot from the hip stays low.
Up at the eye the chest takes the whole of the look's pitch and the neck none (`RAISED_SPINE`,
`RAISED_CHEST`), so the barrel follows the look. It is not raised lying down, swimming, falling, under
a canopy, golfing, poling on skis, getting up, as a zombie or with the hands up.

Others see it: the server sets `FLAG_AIMING` while a soldier holds aim (`BUTTON_ALT`) with a gun, and a
soldier on foot sends `look`, their pitch, so a raised gun points where they look.

### Scopes

The sniper rifle, the AK5 and the Carl Gustaf have a scope (`ItemDef::scope`), and `looks::sights` has a
`Sight` for each: where its lens is from the muzzle bone, its radius, its magnification, and its
crosshair with the range marks under it. Both clients read it; [QUEST.md](QUEST.md#scopes) has the
table and the headset's side. A scoped shot with aim held leaves the eye along the look
(`combat::aim`), not the gun or the shoulder camera's crosshair.

In the browser, holding aim with one of them on foot moves the view in behind the scope
(`Game.aimScope`): from over the shoulder (or the eyes, in first person) to `eyeRelief` behind the
lens on the look's line, eased over `SCOPE_IN_RATE` and no further than the gun is up. The world
round the gun stays near life-size and the lens (`render/scopelens.ts`, `ScopeLens`) shows the engine's
second view ([RENDERING.md](RENDERING.md#the-scope)) taken from the eye along the look, the line the
server fires on, so the crosshair's middle is where the round leaves for.

- **The lens spans `LENS_ANGLE`** (0.27 rad) each way from the eye, 60% of the screen's height, and its
  picture that over the magnification (`pictureFov`), so a thing in the lens is that many times the size it
  is beside it.
- **The crosshair stands upright** however the gun is canted in the hands: the lens is turned in its
  tube each frame.
- **The gun lies along the look.** The body turns and leans after the look a little behind it, so the
  whole figure is turned about the lens each frame until the barrel points along the look
  (`Character.layGunAlong`): the gun is still under the eye however the view turns.
- **Past `SCOPE_ARMS_FROM` of the way in** the body is drawn as in first person, the arms and the gun
  only, and the near plane comes in to `SCOPE_NEAR` so the eyepiece is not cut.
- **The mouse turns slower** by the magnification, and far people are posed as if that much nearer.
- **The lens is dark glass** on anyone else's gun and while nobody looks through.

Seated with a scoped gun, the whole view narrows instead and a mask with a round hole is drawn over it
(`AimMarks`, `scopeMask`).

### Recoil

A shot sets a spring going, a little under critical (`KICK_HZ` 6, `KICK_DAMPING` 0.55): back in about
30 ms, settled by about 150 ms. The runtime layer's kick drives the right hand back along the barrel
and tips the muzzle up about the hand, solving the arm to follow; the left hand is laid on the gun
after it, so it goes too. The chest rocks back with it.

| Gun | Back, m | Muzzle up, rad | Chest, rad |
|---|---|---|---|
| AK5 | 0.02 | 0.04 | 0.025 |
| Revolver | 0.03 | 0.25 | 0.03 |
| Sniper | 0.06 | 0.12 | 0.08 |
| K98 | 0.055 | 0.12 | 0.07 |
| Shotgun | 0.07 | 0.18 | 0.10 |
| AT rifle | 0.08 | 0.10 | 0.12 |
| Carl Gustaf | 0.05 | 0.06 | 0.10 |

Up at the eye a gun is braced and kicks `BRACED` (0.6) of that. It is all cosmetic: the shot leaves
from the camera, and the aim's own climb is [EFFECTS.md](EFFECTS.md)'s. The arm's kick runs within the
runtime layer's range; the chest's everywhere. The local shot kicks once, when fired
(`Game.fireFeedback`), not again when the server's bullet comes back.

### Reloading

Each gun's reload is a clip played by the reload's progress. Its first and last frames are the
stance's idle upper body, and it fades in and out over its first and last `RELOAD_FADE`.

| Clip | Guns | What happens | Length |
|---|---|---|---|
| `reload` | AK5, sniper, K98, AT rifle | The gun tips onto its side; the left hand takes the magazine out (`MAG_OUT`), drops it (`MAG_DROP`), takes a new one from the pouch (`MAG_NEW`), puts it in (`MAG_IN`), and racks the charging handle (`RACK_BACK`, `RACK_GO`) | 2.0 s |
| `reload_shell` | shotgun | Four shells into the loading port (`SHELLS_IN`), then the pump | 2.4 s |
| `pistol_reload` | revolver | The cylinder swings out (`CYLINDER_OUT`), the left hand goes to the pouch and back, the cylinder is flicked shut (`CYLINDER_IN`) | 1.6 s |

The Carl Gustaf is not reloaded: its rounds are a stack.

- **The reload times are the clips' lengths.** `RELOAD_MAG_TICKS`, `RELOAD_SHELL_TICKS` and
  `RELOAD_REVOLVER_TICKS` in `crates/shared/src/items.rs` match `RELOAD_FRAMES` in the build, so the
  clip runs at the speed it was keyed at. A spec in `character.spec.ts` keeps them equal.
- **Where the reload is.** The figure runs a reload on by itself over the gun's reload time (twice with
  an arm gone), held just short of the end until it is over: the local player's from `vitals.progress`,
  another soldier's from when their `FLAG_RELOADING` comes on.
- **The left hand turns the short way between keys.** Each reload keys the left hand by where it is and
  which way the fingers and palm face (`left_keys`), and its turn runs along the curve as a quaternion,
  so the wrist never flips between two keys far apart. No reload turns a bone more than 0.6 rad between
  two frames.
- **The left hand works.** Each key says how far its fingers are curled too: open on the way (`HAND_OPEN`), closed on
  the magazine (`MAG_CURL`), hooked over the charging handle (`HOOK`), pinching a shell or a round (`PINCH`).
- **The magazine.** Between `MAG_OUT` and `MAG_IN` the gun's magazine is hidden and the loose copy shows
  in the left hand, made where the gun's own is at `MAG_IN` so the swap does not jump. The hold lets the
  left hand off the gun by the overlay's weight.
- **Sounds.** The clips' phases are heard (`RELOAD_SOUNDS` in `gait.rs`; `VehicleSounds.handling` in the
  browser, `quest/src/handling.rs` on the Quest): the magazine out and in, the handle back and let go,
  each shell and the pump, the cylinder out and shut. They are synthesised, heard to 35 m. A trigger
  pulled on an empty gun clicks ([AUDIO.md](AUDIO.md)).

## The gait

A figure's pose starts as a blend of the file's clips. Which clips play and how much, how far into
each, and the procedural turns over them are the gait, `client_core::figure::gait`, which both clients
run for every soldier: the browser through `sim-wasm`'s `People` (`client/src/render/people.ts`,
`Character.update` and `seat` telling it what is seen of the soldier), the Quest through
`quest/src/figures.rs`. It hands back the pose and what the scene needs (the news: what is held, where
the doll is, how far the feet lowered the body).

- **One distance-paced phase** keeps the stepping clips in step; each stride is played at the ground
  speed over its pace in `PACES`.
- **The procedural turns** are ops (`Op::Turn`, `Scale`, `Place`) laid on by `turns.rs`: the aim's
  lean, the waist's twist towards the look, breathing, idle glances, weight shifts, leaning into turns,
  the hit springs, lost limbs and a lost head. Both the bones' pose and the far one lay the same ops.
- **The aim follows the look a moment late** (`Follow`, a critically damped spring with a 0.05 s
  half-life), for the pitch the spine, chest and neck lean by and the twist. The gun's line is cosmetic,
  so this costs no aim.
- **Eight ways, the legs turned by the rest** (`way_and_warp`). Walking, running and crouching each
  have a clip for every eighth of a turn round (`WAYS`). One plays at a time: the way nearest where the
  body goes, kept until it goes `GAIT.way_hold` (8°) past halfway to another, so a soldier going along the
  line between two does not flick between them. The legs turn by what is left, at most 22.5°, so the
  clip goes exactly where the body does, and the waist and chest twist back to the look. A gait that
  lacks a way steps in the nearest it has and turns the legs further, up to a quarter turn
  (`WARP_MAX`). A crawl blends its four ways by how much of each it goes.
- **The jump in stages.** Leaving the ground faster than `GAIT.takeoff_vy` (2 m/s) springs off in
  `jump_start`; it hangs in `jump_air` and, coming down from 0.5 m/s, reaches for the ground in
  `jump_fall`, played further through the faster it falls. Walking off a ledge goes straight to the
  fall. A landing harder than `LAND_FROM` plays `jump_land`: standing, as it is; on the move it is
  added to the stride (`Layer::Add`, each bone moved on by as much as the landing has moved it since
  its start), so the body sinks into it without the legs stopping.
- **Switched at once near the camera.** A change of way, springing off, coming down, starting or
  stopping, crouching or standing, lying down or getting up, and a change of what is held switch the
  clips at once within `LAYER_RANGE` (`Seen::near`), and the news asks the layer's inertia to ease the
  pose out of the last one drawn (`News::ease`). The crouch itself goes down at once too; lying down
  keeps its own slower rate, as it reads as a movement. Further off, the clips fade into each other at
  `GAIT.switch` for a moment after a switch, and at `GAIT.blend` otherwise.
- **Tuning** is `looks::figure::GAIT` (blend rates, walk-to-run, the ways and the take-off, freefall, turning on the spot), `SWIM`,
  `HARD` and `FOOTFALLS` (how hard and where feet come down, for the steps heard).
- **Far off, posed less often**: every frame within the quality's animation radius, every second frame
  within twice it, every fourth beyond (`animationFocus`, `skipsFrame`).

The engine's `Animator` still moves the animals, the rooster and the ape in the browser.

## The runtime layer

What makes the body sit on the world rather than play over it, in `crates/client-core/src/figure/ik.rs`,
laid by both clients. It runs only within `LAYER_RANGE` (40 m) of the camera (the Quest: of the middle
of the eyes), a scope's zoom counting as near. Nothing in it allocates once a figure is made.

### Order in a frame

1. The clips are mixed (`rig::Mix`), the trunk squared under an overlay.
2. **Inertia** eases out any jump in that pose, and any switch the gait asks it to (`News::ease`).
3. The gait's ops turn bones (aim, twist, breathing, glances, hit springs) and scale and place those of
   lost limbs and a lost head.
4. The body is placed at its capsule and leaned.
5. **Sway** nods and rolls the head.
6. **Feet** stand the legs on the ground.
7. The **level** turns the right hand so a gun held ready before its own eyes lies along the look
   ([SOLDIER.md](SOLDIER.md#on-foot)).
8. A shot's **kick** drives the right hand back and the muzzle up.
9. The **hold** closes the right hand on the weapon where it now is, and lays the left on it.
10. Getting up from a ragdoll eases out of its pose (`Dolls::ease`), and skis are laid on the snow
    (`fitSkis`).

A seated figure runs 1 to 3 and the hold. Past `LAYER_RANGE` a figure runs 1, 3 and 4 without touching
its bones: it is posed into the far crowd's skin ([below](#posed-in-the-wasm)). Anything that reads a
far soldier's bones calls `Character.materialize` first. The browser stands the feet on
`Crowd.groundAt` through `People.setGround`, and gets back how far they lowered the model in the news's
`LOWERED`. The Quest stands them on `client_core::World::ground_at`, held to the browser's
`Terrain.sample` bit for bit by `ground.checks.generated.json`; it folds lost limbs itself
(`gibs::fold`), so it leaves the gait's scales and places out (`Told::shape` false).

### Feet on the ground

`Feet::fit` takes the clip's pose and the terrain:

- **The hips come down** by the shortfall of the lower planted foot, at most `REACH` (0.45 m). A foot
  swinging out over lower ground does not pull the hips down.
- **Each leg is solved onto its ground** by an analytic two-bone solver (`two_bone`) that keeps the
  knee bending the way it already bends. The whole foot path is raised, so the swing keeps its shape.
- **A planted foot tips to the slope**, up to `TIP_MAX` (0.5 rad). Planted is read from the clip: the
  ankle within `PLANTED` to `LIFTED` (2.5 to 10 cm) of standing flat, and carried over the ground
  slower than `FOOT_STILL` to `FOOT_SWINGING` (0.6 to 1.2 m/s): its speed under the body plus the
  body's own (`News::velocity`). A crouched stride swings the foot forward only a few centimetres up,
  and by height alone would be held and let go again and again through the swing, in steps.
- **A planted foot holds where it came down** until it lifts, so it does not skate when a blend or a
  correction moves the body. It lets go once held `LOCK_SLIP` (22 cm) from where the clip has it, so a
  respawn or a big correction never stretches a leg back.

**Only the terrain is known.** Floors, decks, bridges and roofs are not, so the layer trusts the
terrain only within `ON_GROUND` (35 cm) of where the clip stands the body; elsewhere it fades out. Where
a tile is not loaded the ground is NaN, which fades the layer out under the body and is taken as level
under a foot.

It is off in the air, lying down, sliding, on skis, swimming, seated, getting up, climbing out of a
grave, and with a leg lost.

### The hands on the gun

`ik::Hold` is a weapon's `grip_<name>` clip, found by its item through `looks::figure::WEAPONS`. An item with none (the
club, a disc) keeps the hands its clip gives it.

- **The weapon does not move.** It stays where the clip, the level and the kick have it, so sights, muzzles and scopes
  are the same whatever the hold, and the right hand goes to it (`take_hold`): the arm by the two-bone solver, then
  the fingers and thumb. A wrist that would bend further than `WRIST_BEND` (1.1 rad) swings the elbow out instead
  (`ease_wrist`), by `ELBOW_SWING` (0.4 rad) at most, so it never comes up into the crosshair.
- **The left hand** goes to the weapon's `grip` joint by the same solver (`lay_left`), so it stays on the gun through a
  blend, a flinch's spring, the aim and the twist. An arm too short for a long fore-end brings its shoulder forward, up
  to `SHOULDER_REACH` (5 cm).

The left hand's weight is the stance's clips' summed weight, less a reload's, whose own fingers then show. The crawls are
left out (`grip_clips` in `gait.rs`; the build prints `GRIP <stance>: ...` with every clip whose left hand strays more
than 3 cm). Free hands and the shared clips get no hold.

### Jumps in the pose

Some clips are snapped in rather than crossfaded: climbing out of a grave, getting in or out by a door,
the weights forced while getting up. `Inertia` watches the pose from frame to frame; when a bone turns
further than `SNAP_ANGLE` (0.5 rad) or the root or hips move further than `SNAP_MOVE` (12 cm) in one
frame, it keeps the difference and eases it away by `(1 + kt)·e^(-kt)` (about 0.1 s to half). It
forgets the pose whenever something else had the bones (a ragdoll), or the figure was not drawn or out
of range, so coming back is never taken for a jump.

### The head's sway

`Sway` leaves the head a little behind when speeding up and nods it on when stopping; each footfall's
bob dips it and a sideways shove rolls it. The spring is a little under critical. Accelerations past
25 m/s² (a teleport) are cut off.

## The far crowd

Past `LAYER_RANGE`, a browser soldier is drawn with the far crowd (`client/src/render/far.ts`) instead
of as a clone in the scene. Near, a clone costs the scene's walk over its nodes, its skinning matrices
sent once per mesh (`BoneTable.sync`) and a draw for each mesh; far off, most of that went on drawing
rather than posing.

### Posed in the WASM

- **Posed there, not on the bones.** Far off, `Character.update` tells the gait what is seen
  (`People.update` with `bones` false), and the WASM mixes the clips, lays the turns
  (`client_core::figure::far`, `FarPoses::pose_gait`) and keeps the skin by the soldier's key. Near the
  camera it hands the pose back for the bones instead, with the runtime layer laid on.
- **Placed when the crowd is drawn.** `FarCrowd.flush` asks each member to add itself by key and model
  (`addPosed`), then the WASM writes every drawn soldier's matrices in the world (`People.frame`). The
  far crowd's skin reads them there (`InstanceSkin.source`) through a view of that memory taken again
  each time the renderer reads it: any call into the module can grow its memory, which empties every
  view taken before. A soldier skipping frames keeps its skin there.
- **On the bones when they are needed.** A pose on the bones (the first frame far off, a body lying
  still, a pulled limb, getting up) is flattened by `FarCrowd.pose` and handed to the WASM
  (`setSkinning`). Whatever reads a far soldier's bones (the muzzle, a wound's pin, a stump, a ragdoll
  made from it, an ape's pull, the clone drawn near again) first puts the pose on them
  (`Character.materialize`).
- **Read before anyone is made.** The rig is read from `player.glb` in the WASM while the first tiles
  are prepared (`Crowd.posed`), from only the skeleton, the clips and their numbers cut out of the file
  (`rigOnly`). No `Character` can be made without it.

### Drawn instanced

The engine's `InstanceSkin` draws one `InstancedMesh` for each of the model's meshes, all following one
skin. A character is an instance of each mesh it shows (its body, the gun in hand), and
`InstancedMesh.skinSlots` says whose bones each instance follows. The outfit, gear and skin meshes get a
white material of their own and each instance the character's colour. An instance's matrix only places
its bounds: a sphere 2.2 m round the middle of the body, which holds it lying at full length, culled on
its own. Further off the body is drawn from its coarser copies ([above](#coarser-copies)).

What it does not draw: things made apart from the model (skis and poles, the backpack, a parcel, a golf
club, a disc, a lit headlamp, an open canopy). A character with any of them stays a clone, as does one
in a ragdoll. A hit's whitening is not shown far off. Past `FAR_CAPACITY` (512) the rest stay clones.

On a 200-soldier crowd the far crowd and posing in the WASM each took about 1 ms off the median frame
([PERFORMANCE.md](PERFORMANCE.md)).

## Ragdolls

Knocked down or dying, a soldier or an ape is a physics ragdoll, for show only: where they are stays the
server's. When and why is [SOLDIER.md](SOLDIER.md#knockdown).

### Physics

`crates/sim/src/ragdoll.rs`, `sim::Ragdolls`, which `client_core::figure::ragdoll::Dolls` owns.

- **Its own world.** Ragdolls run in a small Rapier world of their own, stepped once a frame in steady
  `TICK_DT` substeps. The client's main world is stepped only by car prediction, sometimes many times a
  frame, so it cannot host them.
- **Scenery** within 15 m of a ragdoll (ground, buildings, trees, placed cubes) is copied in every 0.5 s,
  the shapes shared, and dropped when no ragdoll is near. **Vehicles are left out**: a copy refreshed
  every 0.5 s would be a car that is not there, so a ragdoll passes through vehicles.
- **The body**: 11 capsules (`PARTS`): pelvis, torso, head and the two halves of each limb, about 75 kg
  in all, placed along the bones of the pose last drawn (`Carriage`). Lost limbs get no part. Parts touch
  only the scenery.
- **Joints** are measured from how a body is built, not from the pose it was thrown in: the waist and neck
  bend within 0.5 and 0.7 rad of straight, and a thigh and an upper arm swing within a cone (1.1 and
  1.5 rad) about the middle of their range (`HIP`, `SHOULDER`), so neither goes far behind the back. Elbows
  and knees are hinges opening 0 to 2.5 rad about the axis the limb is bent about already. A joint past
  its range as the body is thrown starts there and is not wrenched back. Twist is held by a spring
  (`UNTWIST`), since Rapier's twist limit turns over on a limb swung far.
- **Weight**: a part turns as if wider than its capsule (`GYRATION`), and the joints give a little (`HOLD`):
  limbs as thin as their capsules, rigidly held, shake the body they hang from.
- **Jolts**: a limb bent to its limit now and then comes out of the solver at metres a second, even from lying
  still. A step that speeds a body's fastest part up by more than `JOLT` (2.5 m/s), or by more than `STIR`
  (0.5 m/s) and its own speed when it all but lies, is taken again no faster than the body was going
  (`undo_jolts`).
- **Launch**: the body sets off as one at the soldier's throw, turning head over heels about its middle and
  the level axis across the throw, at `SPIN_PER_SPEED` (0.25 rad/s per m/s) up to `SPIN_MOST` (3.5 rad/s).
- **Tether**: a spring pulls every part alike, horizontally, until the pelvis is where the server has the
  soldier, damped towards going as fast as the soldier does, so the body comes to rest as they do. A dead body has none (`Ragdolls::clear_target`).

### Driving it

`client_core::figure::ragdoll`, run by the browser through `People` (`Bodies.knockdowns` tells it who is
down or dead each frame, `People.ragdolls` steps it, `Character.driveRagdoll` and `Ape.driveRagdoll`
put its pose on the model) and by the Quest through `figures::ragdolls`.

- **Who gets one**: every drawn soldier and ape that goes `STANCE_DOWN`, up to
  `looks::ragdolls::CAP` (8) moving at once, nearest the camera first; any more lie in the prone pose.
  Every death gets one whatever the cap: the body dead longest is frozen as it lies to make room.
- **Posing**: each frame the parts pose 13 bones (hips, spine, chest, neck, head, arms, legs) at the
  offsets they had from their parts at the start. Hands, feet and the gun keep their pose. The pose
  and the model's place come back to the browser as locals (`localsPtr`) and the news
  (`NEWS_DOLL_AT`, `NEWS_DOLL_TURN`).
- **Getting up**: when the stance leaves `DOWN` the ragdoll lets go and the soldier gets up with
  `getup_back` or `getup_front`, whichever side they lie on, facing the way the body lies, in 1.5 s
  (`GETUP_TICKS`), while the server holds them on the spot. The clip starts where the body lies and is
  carried to where the server has the soldier over the whole of it (`Dolls::get_up`), easing out of the
  ragdoll's pose over the first `GETUP_BLEND` (0.3 s) by `Dolls::ease`. An ape has no get-up clip and only
  eases into its clips.
- **The local player** sees their own ragdoll; the camera follows their capsule, with a jolt as hard as
  they were thrown.

### Dying

There is no death clip.

- A soldier who dies is made a ragdoll from the pose they died in (`Dolls::update`, `Gore.die` through
  `Character.killed`). One who dies while down keeps theirs and is let go.
- **The throw** is the body's `motion` (a blast or a car) plus the killing blow's (`Dolls::kill`): a
  round knocks the body back at 0.7 × the `Kill`'s power; a headshot throws the body less but the head
  1.2 × as hard, so it snaps back. The `Kill` and the dead flag arrive in either order, so a throw waits
  for its ragdoll, or is pushed into one already made.
- **Blood** from a dying body is pinned to its bones (`Character.pin`): the neck after a headshot, the
  chest after a round or a blast, so it falls with the body.
- A limb the killing blast took comes off the ragdoll (`Ragdolls::sever`). Only overkill (a blast more than
  twice the health left) bursts the body into pieces; a blast or a car that just kills throws it whole, but
  for that limb.
- One who has [passed out](BOTS.md#passing-out) is a ragdoll as anyone knocked down is, and one who bleeds to
  death that way keeps it and is not thrown again.
- **At rest**: once no part has strayed 4 cm in 0.5 s (`Ragdolls::asleep`), the ragdoll is removed and
  the bones keep its pose until respawn. A body lying still costs nothing.
  One unconscious keeps its ragdoll, for it may get up, but is left out of the physics step until it is
  struck, or carried off by more than `ROUSED_PAST` (0.2 m).
- **Laid**: a body first seen already dead, one whose ragdoll cannot be made, and one dying past the cap
  with none to freeze is laid in the crawl's pose at once (`Figure::lay`, `gait::LAIN` seconds into it)
  and held there, lowered to the ground under its standing capsule.

Eight ragdolls tumbling beside a building step and pose in about 0.25 ms a frame in the browser.

## Herds

Deer and stags (`crates/server/src/mechanics/wildlife.rs`) are drawn by their herd
(`client/src/render/herd.ts`), every animal of a kind together, so a world can have herds of hundreds.

- **Clips baked once.** An animal has five clips (`idle`, `graze`, `walk`, `gallop`, `death`) and nothing
  laid over them. Each is baked when the model loads, 30 frames a second, into every bone's skinning
  matrix and the place of each rigid part on a bone (the stag's antlers).
- **A pose is a weighted sum.** `AnimalModel` (`render/animal.ts`) chooses its clips by the
  interpolated speed and the server's grazing flag and keeps each clip's time, the walk and gallop paced
  to the ground speed. Its pose is the nearest two baked frames of each clip, summed by weight.
- **Cross-fades the slow way.** Summed matrices are not blended turns: between a walk and a gallop a leg
  cuts the corner and shrinks. While no clip has `SOLE` (95 %) of the weight, the herd poses the animal on
  the one model it keeps for that, with an `Animator`, and reads the pose off it. A cross-fade takes a
  third of a second.
- **Far off, posed less often**, as a soldier is (`animationFocus`), and placed every frame.
- **Coarser further off** (`LEVELS` in `herd.ts`): from 25 m half the triangles, from 60 m a fifth, from
  120 m about a twelfth, each moving the surface by about a pixel where it starts. They are made as the
  model loads (`loadAnimalModels`) by the engine's `simplifyParts`, collapsing edges least change first,
  so a copy keeps a subset of the model's own vertices and weights; a model's colour parts are
  simplified together so they cannot part at their seams.
- **Drawn in one go.** The herd is a `FarCrowd`: one instanced mesh for each skinned mesh and each rigid
  part, every animal culled on its own by a 2.2 m sphere. The animals presenter flushes each herd once
  its animals are updated (`Animals.end`). A herd draws up to `HERD_CAPACITY` (1,024) of a kind.

What a herd costs the GPU is its skinned vertices, not its pixels, which is why the coarser copies
matter: 2,000 animals drawn whole cost some 7 ms a frame at Retina size, and under 1 ms coarser.
`client/scripts/herd-extra.mjs` puts a herd before the camera for `gpu-bench.mjs --extra`.

## Not done

- **Ground other than terrain** for the feet: floors, stairs and decks would need the sim's ray against
  buildings exposed to the client.
- **Springs on gear and hair**: they are skinned to the chest and head, with no bones of their own.
- **Near soldiers are still on the browser's scene graph** (`updateWorld`, `BoneTable.sync`, the
  attachments).
- **Starts, stops and turning on the spot from Mixamo**: the packs have them, but a stop needs to know
  where the body will stop, which the client does not.
- **The crawl from Mixamo**: its prone crawl is a slow belly crawl pulled by the elbows, in which a
  body with a gun in both hands hardly moves, and it has no sideways crawl, so ours stays.
- **Stride warping**: a stride played faster or slower than its pace, not longer or shorter. The legs
  of a run played at a walk take short quick steps.
- **The driving clip**: the client does not know each car's wheel.
- **The guns' parts do not move**: the bolt, the pump and the cylinder stay put; only the magazine comes
  out. Shells are not drawn in the hand.
- **A reload starts a round trip late** for the player who presses R: it waits for the server.
- **The ragdoll** is the soldier's eleven capsules for the ape too, not shaped to its build.
- **Herds**: every animal's bones are sent every frame, seen or not; the coarser copies swap with no
  fade; the server sends each animal as an entity, so thousands would crowd the snapshots, and would
  want the herd sent as one (where, how it moves, its seed).
