//! Builds the world from OpenStreetMap: buildings and roads inside a bounding box, projected to
//! local metres, cut into square tiles with their collision meshes, plus the manifest with the
//! spawn points. Writes `world.msgpack` and `tiles/{col}_{row}.msgpack` next to it.
//!
//!     cargo run -p osm-import                                  # Backen, Umeå, 2 km square
//!     cargo run -p osm-import -- --center 59.3167,18.0613 --half 300
//!     cargo run -p osm-import -- --bbox 59.3140,18.0560,59.3195,18.0665
//!     cargo run -p osm-import -- --synthetic                   # offline grid city, with hills
//!     cargo run -p osm-import -- --proving --out worlds/proving/world.msgpack   # the proving ground
//!     cargo run -p osm-import -- --dem m708_75.tif             # elevation from a local DTM GeoTIFF
//!     LM_USER=… LM_PASS=… cargo run -p osm-import              # elevation fetched from Lantmäteriet
//!     cargo run -p osm-import -- --cell 0                      # flat ground, no elevation
//!     cargo run -p osm-import -- --no-water                    # skip lakes, rivers and streams
//!     cargo run -p osm-import -- --no-minimap                  # skip the pre-rendered map and its tiles
//!     cargo run -p osm-import -- --maptiles worlds/umea/world.msgpack  # only redraw a world's map tiles
//!     cargo run -p osm-import -- --no-trees                    # skip Umeå's tree register
//!     cargo run -p osm-import -- --refresh                     # download everything again
//!     cargo run -p osm-import -- --clear-cache                 # delete .cache/osm-import
//!     cargo run -p osm-import -- --fetch-osm sweden             # OpenStreetMap offline, from Geofabrik
//!
//! Credentials, data sources and the cache are described in `WORLD.md`.

use osm_import::region::{Place, Region};
use osm_import::{assemble, bushes, cache, canopy, channel, condition, dem, detail, grid, ground, ign, lidar, maptiles, minimap, network, osm, overpass, paint, pbf, progress, proving, roof, sidepaths, species, trees, water};
use anyhow::{Context, Result, bail};
use clap::Parser;
use std::path::PathBuf;

#[derive(Parser)]
#[command(about = "Generate a Ragnarok world file from OpenStreetMap")]
struct Args {
    /// lat,lon of the world's centre, in degrees. Default: central Umeå, so that with the default
    /// `--half` the world reaches from Backen in the west to Nydala in the east.
    #[arg(long, default_value = "63.8225,20.235")]
    center: String,
    /// Half the side of the square around `--center`, metres.
    #[arg(long, default_value_t = 4300.0)]
    half: f64,
    /// south,west,north,east in degrees. Overrides `--center` and `--half`.
    #[arg(long)]
    bbox: Option<String>,
    /// A map editor world (`worlds/<name>/area.json`): build exactly its painted tiles of the global
    /// grid (`grid::TILE`), with the ground sampled at the file's `cell` unless `--cell` is given.
    /// Overrides `--center`, `--half` and `--bbox`; `--tile` stays the grid's.
    #[arg(long)]
    area: Option<PathBuf>,
    /// Side of a tile, metres.
    #[arg(long, default_value_t = grid::TILE)]
    tile: f64,
    /// Distance between terrain height samples, metres; must divide `--tile`. 0 makes the ground
    /// flat. Default `DEFAULT_CELL`, or an `--area` world's own.
    #[arg(long = "cell")]
    cell_arg: Option<f64>,
    /// `--cell` as given, else the area's, else `DEFAULT_CELL`.
    #[arg(skip)]
    cell: f64,
    /// Spacing of the slope map baked into each tile for the client's lighting, metres; must
    /// divide `--tile`. Finer than `--cell`, so a coarse ground can still be shaded by the 1 m height
    /// model. 0 leaves it out.
    #[arg(long, default_value_t = 0.0)]
    detail: f64,
    /// A Lantmäteriet DTM GeoTIFF (SWEREF 99 TM) to take elevation from. Without it, the DTM is
    /// fetched with the credentials in LM_USER and LM_PASS.
    #[arg(long)]
    dem: Option<PathBuf>,
    /// Leave buildings as boxes of their tagged height instead of fitting roofs to the laser data.
    #[arg(long)]
    no_roofs: bool,
    /// France: leave the buildings' colours to the client instead of taking the roofs' from IGN's
    /// aerial photo.
    #[arg(long)]
    no_paint: bool,
    /// Leave out lakes, rivers and streams.
    #[arg(long)]
    no_water: bool,
    /// Take the ground as the height model has it, without levelling it under buildings, cutting
    /// streams into it or grading it to roads and rails (`condition.rs`).
    #[arg(long)]
    raw_ground: bool,
    /// Do not render the top-down map next to the world: `minimap.webp` and the `maptiles/` the game shows.
    #[arg(long)]
    no_minimap: bool,
    /// Only redraw the map of the world at this `world.msgpack` (`minimap.webp` and `maptiles/`, from
    /// its tiles as they are), and exit. A world whose area lays a print of an orienteering map over
    /// its map needs a whole import.
    #[arg(long)]
    maptiles: Option<PathBuf>,
    /// Leave out the trees from Umeå's open data.
    #[arg(long)]
    no_trees: bool,
    /// Leave out the trees found in the laser data (only the register's remain).
    #[arg(long)]
    no_lidar_trees: bool,
    /// Shortest tree to take from the laser data, metres above the terrain.
    #[arg(long, default_value_t = canopy::MIN_HEIGHT)]
    min_tree_height: f64,
    /// Directory of the unpacked NMD2023 species layers (`species.rs`), for Swedish worlds.
    #[arg(long, default_value = "temp-maps/nmd2023")]
    species: PathBuf,
    /// An orienteering map (`.ocd`) to build from where it reaches (`ocad`); an area's `ocad` otherwise.
    #[arg(long)]
    ocad: Option<PathBuf>,
    /// Skip OpenStreetMap and generate a procedural grid city (works offline).
    #[arg(long)]
    synthetic: bool,
    /// Skip OpenStreetMap and generate the proving ground (`proving`): lanes of obstacles, hills, a wood,
    /// a village and an empty field, on 0.5 m ground unless `--cell` says otherwise.
    #[arg(long, conflicts_with = "synthetic")]
    proving: bool,
    /// Overpass API endpoints, tried in order (the public servers are often busy).
    #[arg(long, value_delimiter = ',', default_value = "https://overpass-api.de/api/interpreter,https://lz4.overpass-api.de/api/interpreter,https://overpass.openstreetmap.fr/api/interpreter,https://overpass.kumi.systems/api/interpreter,https://overpass.private.coffee/api/interpreter,https://maps.mail.ru/osm/tools/overpass/api/interpreter")]
    overpass: Vec<String>,
    /// Overpass is asked for squares of about this many metres and the answers merged, so a big
    /// box does not time out. Finished squares are cached.
    #[arg(long, default_value_t = 2000.0)]
    overpass_chunk: f64,
    #[arg(long, default_value = "client/public/world.msgpack")]
    out: PathBuf,
    /// Where downloads are kept between runs (git-ignored). See WORLD.md.
    #[arg(long, default_value = ".cache/osm-import")]
    cache: PathBuf,
    /// Do not read or write the download cache.
    #[arg(long)]
    no_cache: bool,
    /// Download everything again and replace what the cache holds.
    #[arg(long)]
    refresh: bool,
    /// Delete the download cache and exit.
    #[arg(long)]
    clear_cache: bool,
    /// Download a Geofabrik extract (`sweden`, or a path such as `europe/france/bretagne`), or take a
    /// local `.osm.pbf`, index it into `.cache/osm`, and exit. Worlds it covers then read OpenStreetMap
    /// from it, with no Overpass. With `--refresh`, downloads it again. See WORLD.md.
    #[arg(long, value_name = "REGION|FILE")]
    fetch_osm: Option<String>,
    /// Print a `@progress {json}` line on stderr as the stage, its steps and the download rate
    /// change. The map editor runs the importer with this.
    #[arg(long)]
    progress: bool,
}

fn parse_bbox(text: &str) -> Result<[f64; 4]> {
    let values: Vec<f64> = text.split(',').map(|part| part.trim().parse::<f64>()).collect::<Result<_, _>>().context("bbox must be four numbers")?;
    let [south, west, north, east] = values[..] else { bail!("bbox must be south,west,north,east") };
    if !(south < north && west < east) {
        bail!("bbox must be south,west,north,east with south < north and west < east");
    }
    Ok([south, west, north, east])
}

fn parse_center(text: &str) -> Result<(f64, f64)> {
    let values: Vec<f64> = text.split(',').map(|part| part.trim().parse::<f64>()).collect::<Result<_, _>>().context("center must be two numbers")?;
    let [lat, lon] = values[..] else { bail!("center must be lat,lon") };
    Ok((lat, lon))
}

/// The window `[e0, n0, e1, n1]` over the world's whole grid of tiles, in the region's projected
/// coordinates (SWEREF 99 TM, Lambert-93).
fn source_window(args: &Args, place: &Place) -> dem::Window {
    // The square of tiles, which may stick out of the playable square.
    let reach = (2.0 * place.half / args.tile).ceil() * args.tile / 2.0 + args.cell;
    let corners = [(-reach, -reach), (reach, -reach), (-reach, reach), (reach, reach)].map(|(x, z)| place.source(x, z));
    let fold = |init: f64, pick: fn(f64, f64) -> f64, axis: fn(&(f64, f64)) -> f64| corners.iter().map(axis).fold(init, pick);
    [
        fold(f64::MAX, f64::min, |c| c.0),
        fold(f64::MAX, f64::min, |c| c.1),
        fold(f64::MIN, f64::max, |c| c.0),
        fold(f64::MIN, f64::max, |c| c.1),
    ]
}

/// The painted tiles as rectangles of the region's projected coordinates, each grown by
/// `CANOPY_REACH` so a crown or a roof just over a tile's edge is still read. Sweden's tile grid is
/// not aligned with SWEREF's, so each is the box around its four projected corners.
fn painted_rects(args: &Args, place: &Place, mask: &std::collections::BTreeSet<(u16, u16)>) -> Vec<dem::Window> {
    const CANOPY_REACH: f64 = 30.0;
    let half = place.half;
    mask.iter()
        .map(|&(col, row)| {
            let (x0, z0) = (-half + f64::from(col) * args.tile, -half + f64::from(row) * args.tile);
            let corners = [(x0, z0), (x0 + args.tile, z0), (x0, z0 + args.tile), (x0 + args.tile, z0 + args.tile)].map(|(x, z)| place.source(x, z));
            let low = |axis: fn(&(f64, f64)) -> f64| corners.iter().map(axis).fold(f64::MAX, f64::min);
            let high = |axis: fn(&(f64, f64)) -> f64| corners.iter().map(axis).fold(f64::MIN, f64::max);
            [low(|c| c.0) - CANOPY_REACH, low(|c| c.1) - CANOPY_REACH, high(|c| c.0) + CANOPY_REACH, high(|c| c.1) + CANOPY_REACH]
        })
        .collect()
}

/// Lakes, rivers, streams and the sea in local metres, from OpenStreetMap. Empty with `--no-water`
/// or on flat ground (the surface height comes from the DTM).
fn water_map(args: &Args, place: &Place, pieces: Option<&[[f64; 4]]>) -> Result<water::Map> {
    if args.no_water || args.cell == 0.0 {
        return Ok(water::Map::default());
    }
    let frame = place.frame;
    // The whole grid of tiles, which may stick out of the playable square.
    let reach = (2.0 * place.half / args.tile).ceil() * args.tile / 2.0 + args.cell;
    let [south, west, north, east] = match place.region {
        // Exactly the two corners, as always, so the cached answers are found again.
        Region::Sweden => {
            let (south, west) = frame.unproject(-reach, reach);
            let (north, east) = frame.unproject(reach, -reach);
            [south, west, north, east]
        }
        Region::France => osm_import::region::enclosing(frame, reach),
    };
    let local = |ring: &[overpass::LatLon]| -> Vec<[f64; 2]> { ring.iter().map(|p| frame.project(p.lat, p.lon)).collect() };
    // A closed way repeats its first point: drop it.
    let open = |mut ring: Vec<[f64; 2]>| {
        if ring.len() > 1 && ring.first() == ring.last() {
            ring.pop();
        }
        ring
    };
    let mut map = water::Map::default();
    let polygons = |found: &[osm_import::osm_water::Polygon], kind, map: &mut water::Map| {
        for polygon in found {
            map.bodies.push(water::Body { kind, rings: polygon.iter().map(|ring| open(local(ring))).filter(|ring| ring.len() >= 3).collect(), level: None });
        }
    };
    let split = overpass::split([south, west, north, east], args.overpass_chunk);
    let data = osm::load(pieces.unwrap_or(&split), &args.overpass, 3, 15).context("OpenStreetMap water failed; retry later, `--fetch-osm sweden`, or --no-water")?;
    let found = osm_import::osm_water::from(&data);
    polygons(&found.lakes, water::Kind::Lake, &mut map);
    polygons(&found.rivers, water::Kind::River, &mut map);
    map.streams = found.streams.iter().map(|line| local(line)).collect();
    map.river_lines = found.river_lines.iter().map(|line| local(line)).collect();
    // Every shore wanders and curves as a real one does, not in OSM's straight sides (`shoreline.rs`).
    let mut coast: Vec<Vec<[f64; 2]>> = found.coast.iter().map(|chain| local(chain)).collect();
    {
        let mut rings: Vec<&mut Vec<[f64; 2]>> = map.bodies.iter_mut().flat_map(|body| body.rings.iter_mut()).collect();
        let mut lines: Vec<&mut Vec<[f64; 2]>> = coast.iter_mut().collect();
        osm_import::shoreline::smooth(&mut rings, &mut lines);
    }
    // The sea: the coastline in [east, north] metres, closed along the edge of the grid.
    let coast: Vec<Vec<[f64; 2]>> = coast.into_iter().map(|chain| chain.into_iter().map(|[x, z]| [x, -z]).collect()).collect();
    let seas = osm_import::osm_water::sea(&coast, reach);
    for rings in &seas {
        let rings = rings.iter().map(|ring| open(ring.iter().map(|&[x, y]| [x, -y]).collect())).collect();
        map.bodies.push(water::Body { kind: water::Kind::Sea, rings, level: Some(0.0) });
    }
    eprintln!("water: {} lakes, {} river polygons, {} river lines, {} stream lines, {} sea polygons from OpenStreetMap", found.lakes.len(), found.rivers.len(), found.river_lines.len(), found.streams.len(), seas.len());
    Ok(map)
}

/// The terrain under the world, the elevation of its y = 0 and the water over it, from `--dem` or
/// Lantmäteriet, or flat with `--cell 0`. Lakes and rivers are carved into the ground.
/// The ground is shaped to `features` (`condition.rs`); the shaping comes back too, for the detail
/// slopes to follow.
#[allow(clippy::too_many_arguments)]
fn terrain(args: &Args, place: &Place, mask: Option<&std::collections::BTreeSet<(u16, u16)>>, map: &mut water::Map, beside: &channel::Beside, features: &condition::Features, landforms: &[osm_import::ocad::relief::Landform], cliffs: &[osm_import::ocad::relief::Cliff]) -> Result<(shared::terrain::Ground, f64, Option<dem::Dem>, water::Placed, condition::Shaping)> {
    if args.cell == 0.0 {
        return Ok((Default::default(), 0.0, None, Default::default(), Default::default()));
    }
    let (bbox, half) = (place.bbox, place.half);
    let window = source_window(args, place);
    progress::stage("elevation");
    let source = match &args.dem {
        Some(path) => dem::Dem::from_path(path, window)?,
        // IGN's 0.5 m MNT, only under the painted tiles when there are some.
        None if place.region == Region::France => ign::mnt(&mask.map_or_else(|| vec![window], |mask| painted_rects(args, place, mask))).context("IGN's MNT failed; retry later, or pass --dem <file.tif>")?,
        None => {
            let (Some(user), Some(password)) = (std::env::var("LM_USER").ok(), std::env::var("LM_PASS").ok()) else {
                bail!("elevation needs --dem <file.tif>, or LM_USER and LM_PASS (Lantmäteriet credentials), or --cell 0 for flat ground");
            };
            dem::Dem::from_stac(bbox, window, &user, &password)?
        }
    };
    let half_cell = args.cell / 2.0;
    let dtm = |x: f64, z: f64| {
        let (e, n) = place.source(x, z);
        source.mean(e, n, half_cell).map(f64::from)
    };
    progress::stage("ground");
    // The rivers' lines get their banks here, where the height model has their valleys and, unlike when
    // the water was read, the roads and buildings they must get by are known.
    let near_world = |[x, z]: [f64; 2]| {
        let within = half + CHANNEL_MARGIN;
        let tile = |v: f64| ((v + half) / args.tile).floor() as i64;
        let Some(mask) = mask else { return x.abs() <= within && z.abs() <= within };
        [-CHANNEL_MARGIN, 0.0, CHANNEL_MARGIN].into_iter().any(|dx| {
            [-CHANNEL_MARGIN, 0.0, CHANNEL_MARGIN].into_iter().any(|dz| {
                let (col, row) = (tile(x + dx), tile(z + dz));
                u16::try_from(col).is_ok_and(|col| u16::try_from(row).is_ok_and(|row| mask.contains(&(col, row))))
            })
        })
    };
    channel::lay(map, beside, near_world, dtm);
    let surface = water::Surface::new(map, ground::grid(half, args.tile, args.cell)?, dtm);
    // Samples on or inside a painted tile; everywhere else is not read, so it costs no download.
    let (tile_cm, half_cm) = ((args.tile * 100.0).round() as i64, (half * 100.0).round() as i64);
    let wanted = |x: f64, z: f64| {
        let Some(mask) = mask else { return true };
        let (xc, zc) = (((x * 100.0).round() as i64 + half_cm), ((z * 100.0).round() as i64 + half_cm));
        let spans = |v: i64| {
            let c = v.div_euclid(tile_cm);
            // On a border a sample belongs to both tiles.
            if v.rem_euclid(tile_cm) == 0 { vec![c - 1, c] } else { vec![c] }
        };
        spans(xc).iter().any(|&c| spans(zc).iter().any(|&r| c >= 0 && r >= 0 && mask.contains(&(c as u16, r as u16))))
    };
    // After the water, whose levels are the model's: a pit by a shore must not move the lake.
    let model = |e: f64, n: f64| source.mean(e, n, 0.5).map(f64::from);
    let (mut relief, enough) = osm_import::ocad::relief::Relief::fit(landforms, model);
    let (tall_enough, unsure) = relief.add_cliffs(cliffs, model);
    if !cliffs.is_empty() {
        let before = osm_import::ocad::relief::cliff_median(cliffs, model);
        eprintln!("ocad: {} cliffs, median step {before:.2} m in the height model, {tall_enough} tall enough, {unsure} with no clear low side", cliffs.len());
        if args.cell > 1.0 {
            eprintln!("ocad: cliffs need `cell` 1: at {} m they are ramps anyone can walk", args.cell);
        }
    }
    if !landforms.is_empty() {
        eprintln!("ocad: {} knolls and pits, {} shaped into the ground, {} already in the height model", landforms.len(), relief.len(), enough);
    }
    progress::stage("shaping");
    let shaping = condition::Shaping::new(features, |x, z| {
        let (e, n) = place.source(x, z);
        model(e, n)
    });
    let (cells, moved) = shaping.moved();
    eprintln!("shaping: {} buildings, {} streams, {} roads and rails, {} underpasses; {cells} m² of ground moved {:.2} m on average", features.pads.len(), features.streams.len(), features.ways.len(), features.passages.len(), moved / cells.max(1) as f64);
    let shaped = |x: f64, z: f64| {
        let (e, n) = place.source(x, z);
        source.mean(e, n, half_cell).map(|height| f64::from(height) + relief.at(e, n) + shaping.mean(x, z, half_cell))
    };
    let (ground, datum) = ground::build_where(half, args.tile, args.cell, wanted, shaped, |x, z, dem| surface.bed(x, z, dem))?;
    let placed = water::Placed::new(map, &surface, datum, &ground);
    report(map, &placed);
    if !landforms.is_empty() {
        let on_ground = |e: f64, n: f64| {
            let (lat, lon) = place.region.degrees(e, n);
            let [x, z] = place.frame.project(lat, lon);
            Some(f64::from(ground.height_at(x as f32, z as f32)))
        };
        let [knolls, pits] = osm_import::ocad::relief::medians(landforms, on_ground);
        eprintln!("ocad: on the ground, knolls stand {knolls:.2} m and pits go {pits:.2} m deep (medians)");
    }
    if !cliffs.is_empty() {
        let on_ground = |e: f64, n: f64| {
            let (lat, lon) = place.region.degrees(e, n);
            let [x, z] = place.frame.project(lat, lon);
            Some(f64::from(ground.height_at(x as f32, z as f32)))
        };
        eprintln!("ocad: on the ground, the median cliff is a step of {:.2} m", osm_import::ocad::relief::cliff_median(cliffs, on_ground));
    }
    Ok((ground, datum, Some(source), placed, shaping))
}

/// A river drawn as a line is given banks this far past the painted tiles, metres, so it runs out of
/// the world rather than ending at its edge.
const CHANNEL_MARGIN: f64 = 100.0;

fn report(map: &water::Map, placed: &water::Placed) {
    let wet = placed.levels.iter().filter(|&&level| level != shared::world::NO_WATER).count();
    eprintln!("water: {} bodies, {} samples under or beside water, {} stream lines kept", map.bodies.len(), wet, placed.streams.len());
}

/// What the laser data gives. Roofs, decks and trees are each empty when switched off, or without
/// credentials (`--no-roofs`, `--no-lidar-trees`).
struct Laser {
    /// The returns that can be roof.
    roofs: Option<roof::Cloud>,
    /// Bridge deck returns, from a classified cloud only.
    decks: Option<roof::Cloud>,
    trees: Vec<canopy::Detected>,
    /// From a classified cloud's medium vegetation only.
    bushes: Vec<bushes::Bush>,
}

fn laser(args: &Args, place: &Place, mask: Option<&std::collections::BTreeSet<(u16, u16)>>, datum: f64, osm: &overpass::Osm, dem: Option<&dem::Dem>) -> Result<Laser> {
    let none = || Laser { roofs: None, decks: None, trees: Vec::new(), bushes: Vec::new() };
    let want_roofs = !args.no_roofs;
    let want_trees = !args.no_lidar_trees && dem.is_some();
    if args.cell == 0.0 || !(want_roofs || want_trees) {
        return Ok(none());
    }
    let bbox = place.bbox;
    let credentials = match place.region {
        // IGN's LiDAR HD is open.
        Region::France => (String::new(), String::new()),
        Region::Sweden => {
            let (Some(user), Some(password)) = (std::env::var("LM_USER").ok(), std::env::var("LM_PASS").ok()) else {
                eprintln!("no LM_USER / LM_PASS: buildings stay boxes and only the register's trees are planted");
                return Ok(none());
            };
            (user, password)
        }
    };
    let window = source_window(args, place);
    let mut cloud = want_roofs.then(|| roof::Cloud::new(window));
    let mut canopy = want_trees.then(|| canopy::Canopy::new(window));
    let mut decks = (want_roofs && place.region == Region::France).then(|| roof::Cloud::new(window));
    let mut undergrowth = (want_trees && place.region == Region::France).then(|| bushes::Undergrowth::new(window));
    let painted = mask.map(|mask| painted_rects(args, place, mask));
    progress::stage("laser");
    let total = match place.region {
        Region::Sweden => lidar::fetch(bbox, window, painted.as_deref(), &credentials.0, &credentials.1, |p| {
            if let Some(cloud) = &mut cloud {
                cloud.add(&p, datum);
            }
            if let Some(canopy) = &mut canopy {
                canopy.add(&p);
            }
        })?,
        // Classified: roofs read only building returns, and trees only high vegetation, so
        // neither has to tell foliage from roofs by shape.
        Region::France => {
            let squares: Vec<ign::Square> = ign::squares(window)?
                .into_iter()
                .filter(|square| painted.as_ref().is_none_or(|rects| rects.iter().any(|r| square.window[0] < r[2] && r[0] < square.window[2] && square.window[1] < r[3] && r[1] < square.window[3])))
                .collect();
            eprintln!("laser: {} LiDAR HD squares", squares.len());
            let client = reqwest::blocking::Client::builder().build()?;
            lidar::read_files(&client, &ign::clouds(&squares), window, painted.as_deref(), ("", ""), |p| match p.class {
                ign::class::BUILDING => {
                    if let Some(cloud) = &mut cloud {
                        cloud.add(&p, datum);
                    }
                }
                ign::class::BRIDGE => {
                    if let Some(decks) = &mut decks {
                        decks.add(&p, datum);
                    }
                }
                ign::class::HIGH_VEGETATION => {
                    if let Some(canopy) = &mut canopy {
                        canopy.add(&p);
                    }
                    if let Some(undergrowth) = &mut undergrowth {
                        undergrowth.crown(&p);
                    }
                }
                ign::class::MEDIUM_VEGETATION => {
                    if let Some(undergrowth) = &mut undergrowth {
                        undergrowth.add(&p);
                    }
                }
                _ => {}
            })?
        }
    };
    eprintln!("laser: {total} returns{}", cloud.as_ref().map_or(String::new(), |c| format!(", {} kept for roofs", c.len())));
    let mut detected = Vec::new();
    let mut found_bushes = Vec::new();
    if let (Some(undergrowth), Some(dem)) = (undergrowth, dem) {
        found_bushes = undergrowth.detect(|e, n| dem.mean(e, n, 0.5));
        eprintln!("undergrowth: {} bushes", found_bushes.len());
    }
    if let (Some(mut canopy), Some(dem)) = (canopy, dem) {
        // Roofs are not trees: keep the canopy off every building outline. A classified cloud's
        // vegetation has no roofs in it, and masking would only cut crowns that overhang one.
        for way in osm.ways.iter().filter(|way| place.region == Region::Sweden && way.tags.contains_key("building")) {
            let source = |ring: &Vec<osm_import::osm::LatLon>| -> Vec<(f64, f64)> { ring.iter().map(|p| place.region.source(p.lat, p.lon)).collect() };
            // A tree may stand in a block's yard.
            let yards: Vec<Vec<(f64, f64)>> = osm.yards.get(&way.id).map(|yards| yards.iter().map(source).collect()).unwrap_or_default();
            canopy.mask(&source(&way.geometry), &yards, 1.5);
        }
        progress::stage("canopy");
        detected = canopy.detect(|e, n| dem.mean(e, n, 0.5), args.min_tree_height);
        eprintln!("canopy: {} trees at least {} m tall", detected.len(), args.min_tree_height);
    }
    Ok(Laser { roofs: cloud, decks, trees: detected, bushes: found_bushes })
}

/// The aerial photo the roofs' colours come from: France only, and none if IGN does not answer
/// (the colours are a nicety; the client picks its own without them).
fn photo(args: &Args, place: &Place, mask: Option<&std::collections::BTreeSet<(u16, u16)>>) -> Option<paint::Photo> {
    if args.no_paint || place.region != Region::France {
        return None;
    }
    progress::stage("aerial photo");
    let rects = mask.map_or_else(|| vec![source_window(args, place)], |mask| painted_rects(args, place, mask));
    ign::photo(&rects).inspect_err(|error| eprintln!("no roof colours: {error:#}")).ok()
}

/// Distance between terrain height samples when neither `--cell` nor the area says, metres: a
/// power of two, so a 256 m tile is `2^k + 1` samples a side, which the client simplifies best.
const DEFAULT_CELL: f64 = 4.0;

/// The sRGB colour `"#rrggbb"` names.
fn colour(text: &str) -> Option<[u8; 3]> {
    let hex = text.strip_prefix('#').filter(|hex| hex.len() == 6 && hex.is_ascii())?;
    let part = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).ok();
    Some([part(0)?, part(2)?, part(4)?])
}

/// What an editor world's `area.json` asks of the build, past its tiles.
#[derive(Default, serde::Deserialize)]
struct AreaOptions {
    /// The ground resolution (`--cell`), if any.
    cell: Option<f64>,
    /// `"winter"`, or nothing for the world as it always was.
    theme: Option<String>,
    /// Winter: groom the forest paths and tracks too, where OSM maps few ski tracks.
    #[serde(default)]
    groomed_paths: bool,
    /// Winter: leave the lakes and the sea open rather than freezing them, so boats and submarines
    /// still sail.
    #[serde(default)]
    open_water: bool,
    /// The colour of the rivers' deep water, `"#rrggbb"` (`Manifest::river_tint`); nothing for the
    /// usual brown-green.
    river_tint: Option<String>,
    /// Colour the lakes and the sea as the rivers are too (`Manifest::tint_all`).
    #[serde(default)]
    tint_all_water: bool,
    /// The orienteering map to build from (`--ocad`), if any.
    ocad: Option<PathBuf>,
    /// Metres to move that map, east and south, where it was drawn a little off.
    #[serde(default)]
    ocad_shift: [f64; 2],
    /// A render of the orienteering map (JPEG or PNG, placed by a world file beside it if there is one) to
    /// show as the minimap where it reaches.
    minimap_image: Option<PathBuf>,
    /// Public transport: find bus lines along the major roads, for the server to run buses on.
    #[serde(default)]
    buses: bool,
    /// The military airfields to stamp into the ground (GAME-MODES.md#the-front).
    #[serde(default)]
    airfields: Vec<osm_import::airfield::Asked>,
}

fn area_options(path: &std::path::Path) -> Result<AreaOptions> {
    let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))
}

/// Redraws the map of the world at `path` from its tiles: `minimap.webp` and the map tiles beside it.
fn redraw_map(path: &std::path::Path) -> Result<()> {
    use shared::world::{Manifest, Tile, WORLD_VERSION};
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    let manifest = Manifest::decode(&bytes).with_context(|| format!("decoding {}", path.display()))?;
    anyhow::ensure!(manifest.version == WORLD_VERSION, "{} is world version {}, expected {WORLD_VERSION}: import it again", path.display(), manifest.version);
    let dir = path.parent().map(PathBuf::from).unwrap_or_default();
    if let Ok(options) = area_options(&dir.join("area.json")) {
        anyhow::ensure!(options.minimap_image.is_none(), "this world lays a print over its map; import it again to redraw it");
    }
    let mut tiles = std::collections::BTreeMap::new();
    for entry in &manifest.tiles {
        let file = dir.join(entry.path());
        let tile = Tile::decode(&std::fs::read(&file).with_context(|| format!("reading {}", file.display()))?).with_context(|| format!("decoding {}", file.display()))?;
        tiles.insert((entry.col, entry.row), tile);
    }
    let started = std::time::Instant::now();
    std::fs::write(dir.join("minimap.webp"), minimap::render(&manifest, &tiles, None).webp()).context("writing minimap.webp")?;
    let (index, files) = maptiles::render(&manifest, &tiles, None);
    let written = maptiles::write(&dir, &index, &files).context("writing the map tiles")?;
    eprintln!("map: {} tiles in {} levels ({} KiB) in {:.1} s", files.len(), index.levels, written / 1024, started.elapsed().as_secs_f64());
    Ok(())
}

fn main() -> Result<()> {
    let mut args = Args::parse();
    let options = match &args.area {
        Some(path) => area_options(path)?,
        None => AreaOptions::default(),
    };
    args.cell = args.cell_arg.or(options.cell).unwrap_or(if args.proving { proving::CELL } else { DEFAULT_CELL });
    let winter = match options.theme.as_deref() {
        None => false,
        Some("winter") => true,
        Some(theme) => bail!("unknown theme {theme:?}"),
    };
    if let Some(path) = &args.maptiles {
        return redraw_map(path);
    }
    if args.clear_cache {
        let freed = cache::clear(&args.cache)?;
        eprintln!("cleared {} ({} MiB)", args.cache.display(), freed / (1024 * 1024));
        return Ok(());
    }
    cache::init((!args.no_cache).then(|| args.cache.clone()), args.refresh);
    if args.progress {
        progress::events();
    }
    if let Some(what) = &args.fetch_osm {
        let path = pbf::fetch(what, args.refresh)?;
        eprintln!("wrote {}", path.display());
        return Ok(());
    }
    anyhow::ensure!(args.tile >= 20.0, "--tile must be at least 20 m");
    anyhow::ensure!(args.cell == 0.0 || args.cell >= 0.5, "--cell must be 0 or at least 0.5 m");
    let mut print = None;
    // The world's golf course, if it has one: laid out in its tiles, and written beside it for the server.
    let mut course: Option<shared::golf::Course> = None;
    let mut built = if args.synthetic {
        let map = if args.no_water { water::Map::default() } else { assemble::synthetic_water(300.0) };
        let (ground, datum, placed) = if args.cell > 0.0 {
            let surface = water::Surface::new(&map, ground::grid(300.0, args.tile, args.cell)?, |x, z| Some(ground::hills(x, z)));
            let (ground, datum) = ground::build(300.0, args.tile, args.cell, |x, z| Some(ground::hills(x, z)), |x, z, dem| surface.bed(x, z, dem))?;
            let placed = water::Placed::new(&map, &surface, datum, &ground);
            (ground, datum, placed)
        } else {
            Default::default()
        };
        let coarse = ground.clone();
        let mut built = assemble::synthetic_city(300.0, args.tile, ground, placed);
        if args.detail > 0.0 && args.cell > 0.0 {
            // The hills are continuous, so the detail is what the coarse triangles leave out.
            let hills = |x: f64, z: f64| Some(ground::hills(x, z));
            detail::bake(&mut built, &coarse, datum, args.detail, hills, hills);
        }
        built
    } else if args.proving {
        let (ground, _) = ground::build(proving::HALF, args.tile, args.cell, |x, z| Some(proving::height(x, z)), |_, _, height| height)?;
        proving::build(args.tile, ground)
    } else {
        let area = match &args.area {
            Some(path) => {
                #[derive(serde::Deserialize)]
                struct File {
                    tiles: Vec<grid::Tile>,
                    #[serde(default)]
                    region: Region,
                }
                let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
                let file: File = serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
                anyhow::ensure!((args.tile - grid::TILE).abs() < 1e-9, "--area worlds use the global grid's {} m tiles", grid::TILE);
                let layout = grid::layout(file.region, &file.tiles)?;
                eprintln!("area: {} tiles of {}'s grid in a square of {} tiles, {} download blocks", file.tiles.len(), file.region.name(), layout.place.half * 2.0 / grid::TILE, layout.pieces.len());
                Some(layout)
            }
            None => None,
        };
        let mask = area.as_ref().map(|layout| &layout.mask);
        let pieces = area.as_ref().map(|layout| layout.pieces.as_slice());
        let place = match (&area, &args.bbox) {
            (Some(layout), _) => layout.place,
            (None, Some(text)) => {
                let bbox = parse_bbox(text)?;
                Region::at((bbox[0] + bbox[2]) / 2.0, (bbox[1] + bbox[3]) / 2.0).within(bbox)
            }
            (None, None) => {
                let (lat, lon) = parse_center(&args.center)?;
                Region::at(lat, lon).around(lat, lon, args.half)
            }
        };
        let bbox = place.bbox;
        if place.region != Region::Sweden {
            eprintln!("region: {}, frame {:?}", place.region.name(), place.frame);
        }
        // Before the network-flaky step: a world that cannot fit the format should fail in seconds.
        progress::stage("water");
        let mut map = water_map(&args, &place, pieces)?;
        // Like the species, a nicety: a map that cannot be read leaves the world as OSM has it.
        let mut ocad = args.ocad.as_ref().or(options.ocad.as_ref()).and_then(|path| osm_import::ocad::load(path, &place, options.ocad_shift).inspect_err(|error| eprintln!("no orienteering map: {error:#}")).ok());
        if let (Some(ocad), Some(path)) = (&ocad, &options.minimap_image) {
            print = ocad.print(path, &place).inspect_err(|error| eprintln!("no print of the map: {error:#}")).ok();
        }
        // Everything the passes below want, in one read: from the local extract, or from Overpass, whose
        // public servers shed load with 504s (a few rounds over all of them usually get through).
        progress::stage("openstreetmap");
        let split = overpass::split(bbox, args.overpass_chunk);
        let data = osm::load(pieces.unwrap_or(&split), &args.overpass, 3, 15).context("OpenStreetMap failed; retry later, `--fetch-osm sweden`, or --synthetic")?;
        let osm = data.main();
        let osm = match &mut ocad {
            Some(ocad) => {
                eprintln!("ocad: {} roads and paths, {} buildings, {} covers, {} rocks and shrubs over OSM", ocad.roads.len(), ocad.ways.len(), ocad.covers.len(), ocad.planted.len());
                ocad.over(osm, &place)
            }
            None => osm,
        };
        // The pavements and cycle tracks of a street are part of it, not paths of their own.
        // A road cut into several ways is one road, before and after the paths along streets go:
        // a cycleway is judged whole, and what is left of the paths is joined where a branch went.
        let (osm, first) = network::join(osm, place.frame);
        let (osm, beside) = sidepaths::prune(osm, place.frame);
        let (osm, second) = network::join(osm, place.frame);
        eprintln!("paths: {beside} footways and cycleways along a street, and the stumps that led to them, left out");
        eprintln!("roads: {} joints between ways of one road closed", first + second);
        let (osm, jointed) = network::join_tracks(osm, place.frame);
        eprintln!("railways: {jointed} joints between ways of one track closed");
        let (landforms, cliffs) = ocad.as_ref().map_or((&[][..], &[][..]), |ocad| (ocad.landforms.as_slice(), ocad.cliffs.as_slice()));
        // The fuel stations' lots, along the roads, with OpenStreetMap's own buildings on them cleared.
        let fuel: Vec<[f64; 2]> = osm_import::fuel::stations(&data).iter().map(|station| place.frame.project(station.lat, station.lon)).collect();
        let lots = osm_import::fuel::lots(&fuel, &osm, place.frame);
        let (osm, cleared) = osm_import::fuel::clear(osm, &lots, place.frame);
        eprintln!("fuel: {} mapped in OpenStreetMap, {} stations, {cleared} buildings cleared off their lots", fuel.len(), lots.len());
        // The airfields, stamped over whatever the map has there.
        let airfields: Vec<shared::airfield::Field> = options.airfields.iter().map(|asked| osm_import::airfield::field(asked, place.frame)).collect();
        let (osm, [flattened, cut]) = osm_import::airfield::clear(osm, &airfields, place.frame);
        let (osm, opened) = osm_import::airfield::build(osm, &airfields, &options.airfields, place.frame)?;
        let flattened = flattened + opened;
        if !airfields.is_empty() {
            eprintln!("airfields: {} with {flattened} buildings removed and {cut} roads, paths and lines cut off at their edges", airfields.len());
        }
        let mut features = if args.raw_ground { condition::Features::default() } else { condition::Features::from_osm(&osm, place.frame, &map.streams) };
        if !args.raw_ground {
            features.pads.extend(lots.iter().map(|lot| condition::Pad { ring: osm_import::fuel::ring(lot), most: condition::PAD_MAX }));
            // First, so that a house by one is levelled on the ground as the airfield leaves it.
            features.pads.splice(0..0, airfields.iter().map(osm_import::airfield::pad));
        }
        let (ground, datum, dem, placed, shaping) = terrain(&args, &place, mask, &mut map, &channel::Beside::from_osm(&osm, place.frame), &features, landforms, cliffs)?;
        let Laser { roofs: cloud, decks, trees: detected, bushes: found_bushes } = laser(&args, &place, mask, datum, &osm, dem.as_ref())?;
        progress::stage("trees");
        let register = match trees::Register::over(place.region, bbox).filter(|_| !args.no_trees) {
            None => Vec::new(),
            Some(register) => match register.fetch_pieces(pieces.unwrap_or(&[bbox])) {
                Ok(planted) => {
                    eprintln!("trees: {} from {}", planted.len(), register.name());
                    planted
                }
                // The tree data is a nicety; a world without it is still a world.
                Err(error) => {
                    eprintln!("no trees: {error:#}");
                    Vec::new()
                }
            }
        };
        // Like the register, a nicety: without it the laser names the trees.
        let raster = (place.region == Region::Sweden && !detected.is_empty())
            .then(|| species::Species::open(&args.species, source_window(&args, &place)).inspect_err(|error| eprintln!("no tree species: {error:#}")).ok())
            .flatten();
        let mut planted = trees::merge(place.region, register, &detected, raster.as_ref());
        eprintln!("trees: {} from the register, {} from the laser", planted.iter().filter(|t| t.registered).count(), planted.iter().filter(|t| !t.registered).count());
        if let Some(ocad) = &ocad {
            planted = ocad.clear(planted, &place);
        }
        planted.extend(found_bushes.iter().map(|bush| {
            let (lat, lon) = place.region.degrees(bush.e, bush.n);
            trees::Planted { lat, lon, kind: shared::world::TREE_BUSH, height: bush.height, crown: bush.crown, registered: false }
        }));
        planted.extend(ocad.iter_mut().flat_map(|ocad| std::mem::take(&mut ocad.planted)));
        let coarse = (args.detail > 0.0).then(|| ground.clone());
        let photo = photo(&args, &place, mask);
        progress::stage("assemble");
        let ski = if winter {
            let found = osm_import::osm_ski::from(&data);
            eprintln!("ski: {} tracks from OpenStreetMap", found.len());
            let mut found = found;
            if options.groomed_paths {
                let path = |way: &&overpass::Way| matches!(way.tags.get("highway").map(String::as_str), Some("path" | "track" | "bridleway"));
                found.extend(osm.ways.iter().filter(path).map(|way| way.geometry.clone()));
                eprintln!("ski: {} with the forest paths and tracks", found.len());
            }
            found
        } else {
            Vec::new()
        };
        course = {
            let mapped = osm_import::osm_golf::from(&data);
            let laid = osm_import::osm_golf::lay_out(&mapped, |lat, lon| place.frame.project(lat, lon));
            let inside = |[x, z]: [f32; 2]| f64::from(x).abs() < place.half && f64::from(z).abs() < place.half;
            let holes = laid.holes.iter().filter(|hole| inside(hole.tee) && inside(hole.cup)).count();
            eprintln!("golf: {} holes ({holes} inside the world), {} surfaces, {} pins from OpenStreetMap", laid.holes.len(), laid.surfaces.len(), mapped.pins.len());
            let laid = shared::golf::Course { holes: laid.holes.into_iter().filter(|hole| inside(hole.tee) && inside(hole.cup)).collect(), ..laid };
            (!laid.holes.is_empty() || !laid.surfaces.is_empty()).then_some(laid)
        };
        let disc_holes = {
            let mapped = osm_import::osm_disc_golf::from(&data);
            let laid = osm_import::osm_disc_golf::lay_out(&mapped, |lat, lon| place.frame.project(lat, lon));
            eprintln!("disc golf: {} holes of {} lines, {} tees and {} baskets from OpenStreetMap", laid.len(), mapped.lines.len(), mapped.tees.len(), mapped.baskets.len());
            laid
        };
        let lifts = osm_import::osm_lifts::from(&data);
        let bus_stops: Vec<[f64; 2]> = if options.buses { osm_import::buslines::stops(&data).iter().map(|stop| place.frame.project(stop.lat, stop.lon)).collect() } else { Vec::new() };
        drop(data);
        eprintln!("lifts: {} from OpenStreetMap", lifts.len());
        let mut built = assemble::from_osm(&place, args.tile, mask, &osm, &planted, ground, placed, cloud.as_ref(), decks.as_ref(), photo.as_ref(), &ski, ocad.as_ref(), course.as_ref(), &lifts);
        eprintln!("lifts: {} in the world", built.manifest.lifts.len());
        osm_import::fuel::lay(&mut built, &lots);
        eprintln!("fuel: {} stations in the world", built.manifest.fuel_stations.len());
        let felled = osm_import::airfield::lay(&mut built, &airfields)?;
        if !airfields.is_empty() {
            eprintln!("airfields: {felled} trees felled on the way in to them");
        }
        let hardened = osm_import::osm_disc_golf::lay(&mut built, &disc_holes);
        if let Some(first) = built.manifest.disc_golf.first() {
            let (holes, tees, baskets) = (built.manifest.disc_golf.len(), built.manifest.disc_golf.iter().map(|hole| hole.tees.len()).sum::<usize>(), built.manifest.disc_golf.iter().map(|hole| hole.baskets.len()).sum::<usize>());
            let (lat, lon) = place.frame.unproject(f64::from(first.tees[0][0]) / 100.0, f64::from(first.tees[0][1]) / 100.0);
            eprintln!("disc golf: {holes} holes in the world, with {tees} tees and {baskets} baskets; {hardened} trees along them made solid; hole {}'s tee is at {lat:.6}, {lon:.6}", first.number);
        }
        let parking = osm_import::dealer::parking(&osm, place.frame);
        let parks = parking.len();
        osm_import::dealer::lay(&mut built, parking);
        let km2 = built.tiles.len() as f64 * (f64::from(built.manifest.tile_size) / 100_000.0).powi(2);
        eprintln!("dealers: {parks} car parks, {} dealers in the world, {:.1} a square kilometre", built.manifest.dealers.len(), built.manifest.dealers.len() as f64 / km2.max(1e-9));
        if options.buses {
            osm_import::buslines::lay(&mut built, &bus_stops);
            eprintln!("buses: {} stops from OpenStreetMap, {} lines", bus_stops.len(), built.manifest.bus_lines.len());
            for line in &built.manifest.bus_lines {
                eprintln!("buses: a line of {:.0} m with {} stops", line.length(), line.stops.len());
            }
        }
        if let (Some(coarse), Some(source)) = (coarse, dem.as_ref()) {
            progress::stage("detail");
            let model = |half: f64| {
                let place = &place;
                let shaping = &shaping;
                move |x: f64, z: f64| {
                    let (e, n) = place.source(x, z);
                    source.mean(e, n, half).map(|height| f64::from(height) + shaping.mean(x, z, half))
                }
            };
            detail::bake(&mut built, &coarse, datum, args.detail, model(args.cell / 2.0), model(args.detail / 2.0));
        }
        built
    };
    if let Some(tint) = &options.river_tint {
        built.manifest.river_tint = colour(tint).with_context(|| format!("river_tint {tint:?} is not a colour like \"#57522a\""))?;
    }
    built.manifest.tint_all = options.tint_all_water;
    if winter {
        built.manifest.theme = shared::world::THEME_WINTER;
        built.manifest.open_water = options.open_water;
        if !options.open_water {
            osm_import::winter::freeze(built.tiles.values_mut());
        }
    }
    let (buildings, roads, triangles) = built.tiles.values().fold((0, 0, 0), |(b, r, t), tile| (b + tile.buildings.len(), r + tile.roads.len(), t + tile.collision.triangles.len()));
    let cover: usize = built.tiles.values().map(|tile| tile.cover.len()).sum();
    let rails: usize = built.tiles.values().map(|tile| tile.rails.len()).sum();
    let mut by_kind = [0usize; 10];
    for tree in built.tiles.values().flat_map(|tile| &tile.trees) {
        by_kind[usize::from(tree.kind).min(9)] += 1;
    }
    eprintln!(
        "trees: {} birch, {} pine, {} spruce, {} ornamental, {} broadleaf, {} columnar, {} low-wide; {} rocks, {} bushes",
        by_kind[0], by_kind[1], by_kind[2], by_kind[3], by_kind[4], by_kind[5], by_kind[6], by_kind[7] + by_kind[8], by_kind[9]
    );
    let mut graves = [0usize; shared::world::GRAVE_KINDS.len()];
    for grave in built.tiles.values().flat_map(|tile| &tile.graves) {
        graves[usize::from(grave.kind).min(graves.len() - 1)] += 1;
    }
    eprintln!("tombstones: {} headstones, {} crosses, {} low stones", graves[0], graves[1], graves[2]);
    let wheat: usize = built.tiles.values().map(|tile| tile.crops.iter().filter(|&&cell| cell == shared::world::CROP_WHEAT).count()).sum();
    let crops_cell = args.tile / (args.tile / 2.0).round().max(1.0);
    eprintln!("crops: {:.1} ha of wheat", wheat as f64 * crops_cell * crops_cell / 1e4);
    let mut roofs = [0usize; 4];
    for building in built.tiles.values().flat_map(|tile| &tile.buildings) {
        roofs[usize::from(building.roof_kind).min(3)] += 1;
    }
    eprintln!("roofs: {} flat, {} shed, {} gable, {} hip", roofs[0], roofs[1], roofs[2], roofs[3]);
    let yards: usize = built.tiles.values().flat_map(|tile| &tile.buildings).map(|building| building.holes.len()).sum();
    let left = built.left_out;
    eprintln!(
        "buildings: {yards} yards inside them; left out: {} at the world's edge, {} too small, {} at a lift's station, {} in tiles the world does not keep; {} that could not be cut into triangles are in the world as nothing; {} stretches of wall the roof's pieces left bare were stood",
        left.edge,
        left.small,
        left.station,
        left.masked,
        roof::UNCUT.load(std::sync::atomic::Ordering::Relaxed),
        roof::BARED.load(std::sync::atomic::Ordering::Relaxed)
    );
    let (spawns, tile_count) = (built.manifest.spawns.len(), built.tiles.len());
    progress::stage("minimap");
    let map = if args.no_minimap { None } else { Some((minimap::render(&built.manifest, &built.tiles, print.as_ref()).webp(), maptiles::render(&built.manifest, &built.tiles, print.as_ref()))) };
    let (manifest, tiles) = built.into_files();
    progress::stage("write");

    let dir = args.out.parent().map(PathBuf::from).unwrap_or_default();
    // Start from an empty tile directory, so tiles of an earlier, different world do not linger.
    let tile_dir = dir.join("tiles");
    if tile_dir.exists() {
        std::fs::remove_dir_all(&tile_dir).with_context(|| format!("clearing {}", tile_dir.display()))?;
    }
    std::fs::create_dir_all(&tile_dir)?;
    let mut tile_bytes = 0;
    for (path, bytes) in &tiles {
        tile_bytes += bytes.len();
        std::fs::write(dir.join(path), bytes).with_context(|| format!("writing {path}"))?;
    }
    if let Some((map, (index, map_tiles))) = &map {
        std::fs::write(dir.join("minimap.webp"), map).context("writing minimap.webp")?;
        let bytes = maptiles::write(&dir, index, map_tiles).context("writing the map tiles")?;
        eprintln!("map: {} tiles in {} levels ({} KiB)", map_tiles.len(), index.levels, bytes / 1024);
    }
    std::fs::write(&args.out, &manifest).with_context(|| format!("writing {}", args.out.display()))?;
    let course_path = dir.join(shared::golf::COURSE_FILE);
    match &course {
        Some(course) => std::fs::write(&course_path, serde_json::to_string(course)?).with_context(|| format!("writing {}", course_path.display()))?,
        // Not one of an earlier, different world's.
        None if course_path.exists() => std::fs::remove_file(&course_path).with_context(|| format!("removing {}", course_path.display()))?,
        None => {}
    }
    eprintln!(
        "wrote {} ({} KiB) and {tile_count} tiles ({} KiB): {buildings} buildings, {roads} roads, {rails} track pieces, {cover} cover patches, {spawns} spawns, {triangles} collision triangles, hash {:08x}",
        args.out.display(),
        manifest.len() / 1024,
        tile_bytes / 1024,
        shared::world::world_hash(&manifest),
    );
    if let Some(line) = cache::summary() {
        eprintln!("{line}");
    }
    Ok(())
}
