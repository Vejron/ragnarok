# Vehicles XXIX: the Gullwing

The Roadster (`KIND_ROADSTER`) has a new body. The open 2026 wedge is gone. In its place is a flat, sharp-edged eighties coupé in bare brushed steel, with two seats behind glass under gull-wing doors. It stands higher off the ground on bigger wheels. In the game it is called the Gullwing. The kind, its id (10), its consts and `roadster.glb` keep the old name, so the wire, the worlds and the scenarios are unchanged.

## In play

| Id | Kind | In the game | Seats | Top speed | What it is |
|---|---|---|---|---|---|
| 10 | `KIND_ROADSTER` | Gullwing | 2 | 62 m/s | A steel wedge coupé on gull wings, with an electric motor and cold-gas thrusters |

- **Ordinary controls** (since [VEHICLES-XXX.md](VEHICLES-XXX.md)): Shift boosts its motor as on the other cars, and Space is the handbrake. The hop and hover it had went to the Sentinel, on Shift there.
- **Ground clearance.** The wheels grow from 0.32 m to 0.34 m and the springs rest 6 cm longer (`ROADSTER_SUSPENSION_REST`, 0.28 m). It now settles at `ROADSTER_RIDE_HEIGHT` 0.477 m, measured by `ride_heights_differ_between_cars`. That puts its belly 18 cm off the ground, up from 10 cm and higher than the Manta's 12 cm.
- **Behind glass.** Its crew is `Glazed`, as a saloon's is. The two seats are seen through the windscreen, the side glass and the rear glass (`glass: 0.4` in `render/car.ts`). A round goes through the glass to whoever sits behind it, and the cabin is a `Solid::cabin` measured off the model.
- **Gull-wing doors** ([DOORS.md](DOORS.md)). The driver and the passenger get in and out by their doors, as a saloon's front seats do. Each door lifts up and out on a hinge along the roof, 1.4 rad (`GULL_SWING`), so its foot ends up well over head height.
  - Struts hold a door's weight, so on a parked car it stays where it was left.
  - Gravity is otherwise the only thing that swings it, so the car's bobbing on its springs moves it.
  - The wind along the car does not catch it.
  - It snags and is torn off as a saloon's door is, and rounds, blasts and crashes take it off the same way.
- **Paint** is one steel grey (`0xb9bdc1`), whoever drives it.

## The model

```sh
/Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_car.py -- --only roadster --preview <dir> [--open 1.4]
```

`build_roadster` in `build_car.py` builds about 2,000 triangles:
- a long low nose rising in a straight wedge to a steep windscreen;
- a flat roof, and a fastback of glass under seven black louvres;
- steel sail panels behind the doors;
- a black lower body, bumpers and rubbing strip;
- four square lamps beside a slatted grille, and a full-width ribbed band of tail lamps;
- flat finned steel wheel discs;
- inside, two buckets, a dash and the steering wheel;
- the ten thruster nozzles under it, as before.

The doors are `door_FL` and `door_FR`. Each carries its lower skin, side glass and half of the roof, and is dark inside. Its origin is the roof hinge's front end (`DoorDef::pivot`), and the game turns it about the car's length. `--open` turns them so in the preview. The script prints the door's measurements, and `ROADSTER_DOOR` copies them.

## How the doors are made

- `DoorDef` gains `hang`:
  - `Hang::Front` is the saloons' upright hinge on the door's front edge;
  - `Hang::Roof { x, y }` is a hinge running along the car at the roof.
- `hinge`, `length` and `height` still describe the door shut (the front of its foot, outside), so `spot`, `holds` and the damage to doors are unchanged. `DoorDef::gull` makes a gull wing, and `DoorDef::pivot` is where either kind of door turns.
- On the server, `doors.rs` works out three things from the hang, and `free_swing` and `snag` use them as they are:
  - `face_of`, its outward face;
  - `tip_of` and `root_of`, the ends of the rays that look along the door;
  - `reach`, from what the door turns on out to its free edge.
- A gull wing's struts add back gravity's pull on level ground.
- The tables (`tables.generated.json`) carry each door's `pivot` and whether it is `gull`. `CarWear.swingDoors` turns a gull wing about +Z by each door's own `swing`.
- There is no protocol change: the `doors` component already sends how far open each door is as a share of its own swing.

## Tests

- `a_gullwing_driver_climbs_out_under_a_door_that_lifts_and_is_pulled_down_behind_them` and `a_parked_gullwings_door_stays_up_on_its_struts` (server).
- `every_door_hangs_on_its_cars_side…` (shared) checks that a gull wing hangs from the roof on its own side, over its seat's head.
- `car.spec.ts` checks that each door node sits on its pivot, and that a gull wing's foot lifts up and out over the roof.
