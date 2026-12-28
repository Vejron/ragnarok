// GENERATED from crates/shared/src/world.rs by scripts/gen-consts.ts. Do not edit:
// change the Rust and run `npm run gen:consts`.

export const WORLD_VERSION = 49

/** `Manifest::theme`: the world as it always was. */
export const THEME_PLAIN = 0

/** `Manifest::theme`: snow on everything, lakes frozen, ski tracks where OSM has them. */
export const THEME_WINTER = 1

/** Metres per degree of latitude; longitude is scaled by cos(latitude). */
export const METRES_PER_DEG_LAT = 110540.0
export const METRES_PER_DEG_LON = 111320.0

/**
 * The latitude longitude is scaled at, for every world: one fixed scale, not the origin's, so
 * worlds cut from the same global tile grid (`osm-import`'s `grid.rs`) agree on where a tile is
 * wherever their origins are.
 */
export const SCALE_LATITUDE = 63.8225

/** A chair lift, as OpenStreetMap's `aerialway=chair_lift` (and `mixed_lift`). */
export const LIFT_CHAIR = 0

/** A surface lift that drags skiers up: a T-bar, a button lift or a rope tow. */
export const LIFT_DRAG = 1

/** A cabin lift: a gondola or a cable car. */
export const LIFT_CABIN = 2

/** Any other lift, such as a magic carpet. */
export const LIFT_OTHER = 3

/** `Tile::stones`: the share of a cell's ground under stones, out of this. */
export const STONES_DENSITY = 0x7f

/** `Tile::stones`: set where the stones are the angular blocks of a boulder field. */
export const STONES_ANGULAR = 0x80

/** `Tile::crops`: nothing is grown in the cell. */
export const CROP_NONE = 0

/** `Tile::crops`: wheat, standing `CROP_HEIGHT` high. */
export const CROP_WHEAT = 1

/** A wire fence on wooden posts, waist high. */
export const LINE_FENCE = 0

/** A game fence: wire netting two metres high on tall posts. On an orienteering map, impassable. */
export const LINE_FENCE_HIGH = 1

/** A power line on wooden poles, with three wires on a crossarm. */
export const LINE_POWER = 2

/** A major power line on steel pylons. */
export const LINE_POWER_MAJOR = 3

/** A low stone wall, as round a garden or a field. */
export const LINE_WALL = 4

/** A high stone wall, over head height: a town's wall, or one mapped as tall. */
export const LINE_WALL_HIGH = 5

/** A steel guard rail on posts down the middle of a divided road, as on a Swedish 2+1 road (mitträcke). */
export const LINE_GUARDRAIL = 6

/** Units per unit of slope in `Tile::detail`: a slope of 2 (63°) is 127. */
export const DETAIL_SLOPE_SCALE = 63.5

/** The step `Tile::reach` counts in, metres: a byte reaches 1020 m, wide enough for every swell. */
export const REACH_STEP = 4.0

/** The step `Tile::flow` counts in, m/s: a byte holds up to 6.35 m/s, faster than any rapid. */
export const FLOW_STEP = 0.05

/**
 * The step `Tile::stir` counts in, 1/s: a byte holds up to 0.635 a second, more than the water
 * spins or wells up anywhere but over a boulder.
 */
export const STIR_STEP = 0.005

/**
 * How much water runs between one of a river's streaks and the next, m³/s (`Tile::lane`): the
 * streaks follow the current, part round a boulder and crowd together where the water is fast or deep.
 */
export const LANE_FLUX = 10.0

/**
 * The steps of `Tile::lane` to one `LANE_FLUX`: it counts the water in 1024ths of a streak and wraps
 * round every 64 streaks (`i16`), which the client's noise repeats over too.
 */
export const LANE_STEPS = 1024.0

/**
 * The step a tile's ground heights are rounded to when written, centimetres. Finer steps are noise
 * in the elevation data, and dropping them makes the written heights (`heights`), most of what a
 * client downloads, a fifth smaller again after compression. On a 1 m grid it moves the lighting by
 * under half a percent and changes a slope by at most 2 cm a metre. 5 cm would save a fifth more,
 * but turns gentle slopes into terraces whose slope changes by up to 8 cm a metre.
 */
export const GROUND_STEP = 2

export const ROOF_FLAT = 0
export const ROOF_SHED = 1
export const ROOF_GABLE = 2
export const ROOF_HIP = 3

/** `Building::clad[0]`: the map does not say what the walls are of. */
export const CLAD_UNKNOWN = 0

/** Walls of boards, or of timber. */
export const CLAD_WOOD = 1

/** Walls of brick. */
export const CLAD_BRICK = 2

/** Rendered walls: plaster over brick, block or concrete, or bare concrete. */
export const CLAD_RENDER = 3

/** Walls of cut stone. */
export const CLAD_STONE = 4

/** Walls of profiled sheet metal. */
export const CLAD_SHEET = 5

/** `Building::clad[1]`: the map does not say what the roof is laid with. */
export const ROOFING_UNKNOWN = 0

/** A roof of tiles or slates, laid in courses. */
export const ROOFING_TILES = 1

/** A roof of sheet metal with standing seams. */
export const ROOFING_SHEET = 2

/** A roof of felt, tar paper or a membrane. */
export const ROOFING_FELT = 3

/** A roof of wooden shingles. */
export const ROOFING_SHINGLES = 4

/** A building like any other: a house, a block, a barn. */
export const BUILDING_PLAIN = 0

/**
 * A church or a chapel: a few tall round-headed windows along its long walls, a door and a round
 * window in a gable end, and one open hall inside (`windows::openings_of`, `interior::rooms`).
 */
export const BUILDING_CHURCH = 1

/**
 * A barn, a cowshed or a hay barn out in a field: a gate wide enough to drive in by in a long
 * wall, a few small windows or none, and one hall inside under a sheet-metal roof.
 */
export const BUILDING_BARN = 2

/**
 * What stands beside a house: a garage, a shed, a storehouse. One storey, a wide door and one
 * small window.
 */
export const BUILDING_OUTBUILDING = 3

/**
 * A factory, a workshop or a warehouse: sheet-metal walls, a gate for lorries in each long wall,
 * a ribbon of windows high up, and one hall inside.
 */
export const BUILDING_HALL = 4

/**
 * A shop or a supermarket: a front of tall panes with its door in the middle, and blank walls
 * round the rest of its one hall.
 */
export const BUILDING_SHOP = 5

/** A block of flats, a dormitory or a hotel: a house's rows of windows and floors, in render or brick. */
export const BUILDING_FLATS = 6

/**
 * A school, a library, a town hall or a police station: big windows a storey apart, a double
 * door, floors and stairs, in yellow or red brick.
 */
export const BUILDING_PUBLIC = 7

/** A cabin or a hut out on its own: a small house of dark timber. */
export const BUILDING_CABIN = 8

/**
 * An old wooden house, as on a farm or in the old part of a village: tall narrow windows close
 * together, in falu red, ochre or white boards.
 */
export const BUILDING_FARMHOUSE = 9

/** A villa of the 1960s and 70s: wide low windows far apart, in brick, pale boards or render. */
export const BUILDING_VILLA = 10

/**
 * A fire station: a row of garage doors for the engines in its front, a public building's windows
 * round the rest, and one hall inside to drive into.
 */
export const BUILDING_FIRE_STATION = 11

/**
 * A section of a bridge: its deck, edge beams, railings and pier between two mid-spans
 * (`osm-import`'s `bridge::sections`). Drawn and collided from its own concrete, carved by blasts as
 * a house is but much harder to hurt (`combat`), standing on the ground under it rather than on its
 * lowest cells; no windows, no inside, no colours of a house. Its roof is the top of the deck, the
 * roadway, painted as what it carries (`DECK_ASPHALT`, `DECK_PLANKS`, `DECK_BALLAST`); everything else is
 * its walls, in `BRIDGE_CONCRETE`.
 */
export const BUILDING_BRIDGE = 12

/**
 * The colour of a bridge's concrete, `0xRRGGBB`: its sections' walls (sides, piers, edge beams and
 * railings).
 */
export const BRIDGE_CONCRETE = 0xb8b6ae

/**
 * The colour of the top of a deck that carries a paved road or path, `0xRRGGBB`: the road's
 * asphalt, drawn with its pattern.
 */
export const DECK_ASPHALT = 0x6e6e70

/**
 * The colour of the top of a deck that carries a footpath or a track, `0xRRGGBB`: weathered timber
 * planks laid across it.
 */
export const DECK_PLANKS = 0x8a7356

/**
 * The colour of the top of a deck that carries a railway, `0xRRGGBB`: the track's bed of crushed
 * stone. The sleepers and rails on it are the tile's `rails` (`Rail::deck`).
 */
export const DECK_BALLAST = 0x8a8478

/**
 * A lean-to (vindskydd) out on a trail or by a ski slope: three timber walls and a roof that is high
 * over the open side and falls towards the back, no door and no windows. `Building::front` is the
 * way the open side faces (OSM `direction`), and the importer leaves that wall out.
 */
export const BUILDING_SHELTER = 13

/**
 * A terrace (radhus, `building=terrace`): a row of homes under one roof, each with its own front
 * door along the side facing the road (`Building::front`), and windows on every storey of every
 * wall, its gardens' side included.
 */
export const BUILDING_TERRACE = 14

/** How many kinds of building there are. */
export const BUILDING_KINDS = 15

/** White dashed lines along both edges, as on Swedish country roads (kantlinje): 1 m of paint, 2 m gap. */
export const MARK_EDGE = 1

/** Solid white lines along both edges, as on a motorway or a motorroad. Wins over `MARK_EDGE`. */
export const MARK_EDGE_SOLID = 2

/** Dashed lines between lanes that run the same way: 3 m of paint, 9 m gap. */
export const MARK_LANES = 4

/** A dashed line between the two directions: 3 m of paint, 9 m gap. */
export const MARK_CENTRE = 8

/** A solid line between the two directions (spärrlinje), where overtaking is barred. Wins over `MARK_CENTRE`. */
export const MARK_CENTRE_SOLID = 16

/** No edge line on the left of the way its points run: a carriageway with a barrier beside it on that side. */
export const MARK_NO_LEFT_EDGE = 32

/**
 * The edge line on the left of the way its points run is solid: a carriageway of a slow divided road,
 * paved up to the other one, where the line between them may not be crossed.
 */
export const MARK_LEFT_SOLID = 64

/** A track on its own ballast bed, with sleepers. */
export const RAIL_TRAIN = 0

/** A track set flush into the street. */
export const RAIL_TRAM = 1

export const COVER_WATER = 0
export const COVER_WOOD = 1
export const COVER_PARK = 2
export const COVER_FARM = 3
export const COVER_SAND = 4

/** Paved ground round shops, schools and garages. */
export const COVER_URBAN = 5
export const COVER_INDUSTRIAL = 6

/** Forest with undergrowth, from an orienteering map's greens: the higher, the denser. */
export const COVER_THICKET_SLOW = 7
export const COVER_THICKET_WALK = 8
export const COVER_THICKET_FIGHT = 9

/**
 * Marsh, by how wet: the plain kind is ordinary marsh, deep marsh cannot be crossed and has open
 * pools, faint marsh is damp ground.
 */
export const COVER_MARSH = 10

/** Bare rock: OSM's `natural=bare_rock`, and an orienteering map's rock and the ground along its cliffs. */
export const COVER_ROCK = 11
export const COVER_MARSH_DEEP = 12
export const COVER_MARSH_FAINT = 13

/**
 * A golf course's playing surfaces, from OSM's `golf=*`: mown fairway, the green, a tee and a
 * bunker's sand.
 */
export const COVER_GOLF_FAIRWAY = 14
export const COVER_GOLF_GREEN = 15
export const COVER_GOLF_TEE = 16
export const COVER_GOLF_BUNKER = 17

/** The gardens of a residential area (`landuse=residential`): mown lawn, with gravel round the houses. */
export const COVER_GARDEN = 18

/** Asphalt laid as an area, not as a road: a car park (OSM's `amenity=parking`). */
export const COVER_ASPHALT = 19

/** An upright slab with a rounded top. */
export const GRAVE_HEADSTONE = 0

/** A stone cross on a plinth. */
export const GRAVE_CROSS = 1

/** A low, wide slab leaning back on its base. */
export const GRAVE_LOW = 2

/** What a tombstone takes before it breaks: a round does it, or any blast near it. */
export const GRAVE_HP = 10

export const TREE_BIRCH = 0
export const TREE_PINE = 1
export const TREE_SPRUCE = 2
export const TREE_ORNAMENTAL = 3
export const TREE_BROADLEAF = 4
export const TREE_COLUMNAR = 5
export const TREE_LOWWIDE = 6

/** A rounded boulder. `height` is its height and `crown` its radius. */
export const TREE_ROCK_BOULDER = 7

/** A low, wide slab of rock. */
export const TREE_ROCK_SLAB = 8

/** A shrub, never solid: something to walk through and hide behind. */
export const TREE_BUSH = 9

/** A golf hole's flagstick and the cup it stands in, never solid. `height` is the pole's. */
export const TREE_FLAG = 10

/**
 * A disc golf basket: a pole with a tray, chains hanging over it from a band at the top. Always
 * solid, up to the tray's floor, so a disc dropped in from above lies in it. `height` is the band's
 * top, `consts::BASKET_HEIGHT`.
 */
export const TREE_BASKET = 11

/** The roads that are driven on, asphalt whatever their `surface` tag says: there is no gravel road. */
export const ROAD_MAJOR = 0
export const ROAD_MINOR = 1
export const ROAD_PATH = 2

/**
 * Worn into the ground, from an orienteering map: a vehicle track's two ruts, and a trace barely
 * worn into the ground.
 */
export const ROAD_TRACK = 3
export const ROAD_FAINT = 4

/** A footway or cycleway with asphalt on it: drawn and ridden as asphalt, walked as a path. */
export const ROAD_PAVED_PATH = 5
