# Vehicles XXVIII: the Strv 122

The Stridsvagn 122: the Swedish Leopard 2 with a wedge of add-on armour on its turret, at its real size. It is the heaviest and best-armoured tank in the game, with the tank's ([VEHICLES-XVI.md](VEHICLES-XVI.md)) three seats and controls.

## In play

| Id | Kind | In the game | Seats | Top speed | Off the line | What it is |
|---|---|---|---|---|---|---|
| 56 | `KIND_STRV122` | Strv 122 | 3 | 17 m/s | 8 m/s² | A 120 mm gun in a wedge turret on a long, flat-glacis hull, with a machine gun on the roof |

- **Seats.** The driver (seat 0) sits at the front right of the hull, and the gunner (seat 1) aims the turret and fires the 120 mm gun looking down its sight. The commander (seat 2) works a 7.62 mm machine gun on the roof hatch, turning up to 90 degrees either side of the cannon and elevating high enough for aircraft, as the tank's roof gunner does; it jams after about six seconds of holding the trigger. The real tank's fourth man, the loader, is not a seat.
- **The size is the real one's.** The hull is 7.72 m long, 3.54 m wide over the skirts and its roof 1.85 m off the ground; the turret's roof is 2.6 m up and the gun reaches 2.25 m past the nose, 9.97 m long in all. Heavier than the Strv 104: the hull's box at 560 kg/m³ is about 20 tonnes, and a ram from it throws a tank aside.
- **Handling.** A quicker top speed than the Strv 104 (17 m/s against 12) for its far stronger engine, and a slower pivot (1.0 rad/s against 1.1). `a_strv122_outruns_the_tank_and_stays_upright_pivoting_flat_out` and `a_strv122_settles_at_its_ride_height` measure it, and `STRV122_RIDE_HEIGHT` (1.18 m) is that. It rides over metre-high humps and up 35 degree slopes as the other tracked vehicles do, a little slower between the crests for its length.
- **Armour** ([ARMOR.md](ARMOR.md)). The glacis is 80 mm but lies at 76 degrees, so a level shot has four times that to get through; the turret's front is 120 mm, sloped, with a 100 mm mantlet, and the turret's sides 45 mm. The roof, the engine deck and the belly are thin, 12 to 15 mm. The driver's periscope in the glacis and the gunner's sight beside the mantlet can be shot into. The turret can be knocked off (`STRV122_TURRET_HP`, 110), which kills the gunner and silences the gun. Its 255 hit points are the most a vehicle can have.
- **Cannon.** The tank's shell and high-explosive round at the same reload, aimed and laid for drop as every mounted gun is. It depresses 9 degrees and elevates 19.
- **Not at the dealer, and not in the traffic.** It appears only where the map editor places it ("Strv 122", ★), and is placed in `worlds/vindeln/area.json` beside the Strv S.
- **Sound.** A turbocharged V12 diesel (`DIESEL_V12`) through a four-speed box.
- **Paint** is the Swedish splinter camouflage, three tones in angular patches: light green, NATO green and black, in three schemes handed out by vehicle id, one faded for winter.

## The model

```sh
/Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_strv122.py -- --preview <dir>
```

`build_strv122.py` writes `client/public/models/strv122.glb`, 3,800 triangles, built from the photographs and drawings of the real tank: the flat glacis with its spare track-link rails, tow cables, lamps and driver's periscopes; a full-width hull with the side skirts in six hinged panels a side over seven road wheels (the sprocket at the back, where the engine is, and the idler at the front, with four return rollers); two round fan grilles on the engine deck; and the wedge turret, a narrow front flaring out through two slabs of add-on armour, with smoke dischargers on the flanks, a deep bustle with its stowage bin, the commander's cupola and machine gun at the back right of the roof, a tall periscope block, the gunner's sight, and the loader's hatch. The gun has a rubber-covered mantlet, a thermal sleeve, a fume extractor and the muzzle reference sensor on its end.

`Strv122Model` (`render/strv122.ts`) is a `TankModel`: the game yaws `turret`, pitches `gun`, slides it back on recoil, turns `mg` and nods `mg_gun`, and rolls the wheels with the tracks.

## Protocol

No message and no component changed. The kinds a client must know grew by one ([NETWORKING.md](NETWORKING.md)).

## Tests

- `crates/sim/src/vehicle/tests.rs`: `a_strv122_settles_at_its_ride_height`, `a_strv122_outruns_the_tank_and_stays_upright_pivoting_flat_out`, and it is in the step, hump and slope tests of the tracked vehicles.
- `crates/server/src/mechanics/gunnery/tests.rs`: `a_strv122_gunner_turns_the_turret_and_fires_the_120_mm_gun_slowly` and `a_strv122_commander_fires_the_roof_gun_which_jams_when_hot_and_clears`.
- `crates/shared/src/vehicles.rs` and `crates/server/src/mechanics/armor/tests.rs` check that every face of its outline meets its own plate.
- `strv122.spec.ts`: its nodes, size, barrel, roof gun, heads and seats.
