# The vehicle overview

The vehicle overview is one page with every vehicle kind in the game, served by the game at `/vehicles/index.html` ([client/public/vehicles/index.html](../client/public/vehicles/index.html)) and linked from the settings page's header. It is grouped by archetype (civilian cars, service and utility, snow, light armed, armour, guns, aircraft, boats, walkers, drones and missiles). Each kind gets a card with its picture, its key numbers (health, top speed, mass, seats and its thickest plate) and four sections: weapons, armour, mobility and size, and health and crew. A filter box narrows the page by name, archetype, weapon or way of moving, and `/vehicles/index.html?q=tank` opens it already filtered. The service worker leaves `/vehicles/` alone (`navigateFallbackDenylist` in `client/vite.config.ts`), so it is fetched as itself rather than as the game.

Nothing on the page is typed in by hand. It is built in three steps, each reading what the step before wrote:

```sh
VEHICLE_SHEET=1 cargo test -p server -- writes_the_vehicle_sheet        # docs/vehicles/vehicles.json
/Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/render_overview.py   # client/public/vehicles/img/<slug>.webp
node tools/vehicles/build_overview.mjs                                 # client/public/vehicles/index.html
```

Run the first and the last after changing a vehicle's numbers, and the second as well after changing a model.

## The numbers

`crates/server/src/mechanics/vehicles/sheet.rs` reads every `VehicleDef` in `shared::vehicles::VEHICLES`. It lives in the server crate because a shell's blast and penetration (`burst_of`, `pen_of` in `mechanics/projectiles.rs`) are the server's, and the hull's mass is the sim's (`sim::hull_mass`, the mass `Physics::add_car` gives the hull).

- **Archetype, file name and model** come from the sheet's own `KINDS` table, since nothing in a definition says what a vehicle is for. `every_vehicle_kind_is_on_the_overview_once_under_a_listed_archetype` fails when a new kind is missing from it, and `every_overview_model_is_a_file_the_client_has` fails when a model it names is not in `client/public/models/`.
- **Top speed** is `Spec::max_speed` for most kinds. A plane's is its level-flight top, √(thrust / drag). A walker's is its `Gait::max_speed`. A drone's, a loitering drone's and a missile's are their `*_SPEED` constants. A helicopter's comes out of its rotor and drag, not from one number, so the sheet carries the "flat out" speeds that `heli.rs` and `air_ambulance.rs` give.
- **Mass** is the hull's alone. A kind's other solids (turret, wings, legs) weigh nothing in the physics.
- **Weapons** are the `mounts`. The rate is `60 / cooldown`. "Jams after" is how many rounds a cold barrel takes to reach 255 heat. A shell's range is its speed times its life, before gravity bends it. A drone, a loitering drone and a missile are their own warheads, and show their `DroneDef` blast.
- **Armour** lists each `Plate` in the order the server matches them, then the internal modules a round that gets through can hit.

## The pictures

`tools/vehicles/render_overview.py` loads each model named in the sheet from `client/public/models/` and renders it from ahead, to the right and above, in Workbench at 720×405 on a transparent background. The camera is fitted to the mesh as it is drawn. A vehicle is given the paint the clients give it first (its kind's first coat, or a Titan's first armour colour, from `crates/looks` through `client/src/render/looks.generated.json`), because its model's own paint is a stand-in; camouflage is left as modelled. Kinds the client draws in code (the drones, the missile, the mortar, the Pak, the raft, the ship, its guns and the submarine) have no model, and get their hull's side outline to scale instead.
