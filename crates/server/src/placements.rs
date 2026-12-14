//! What the map editor placed by hand in a world: its spawn points, vehicles, items and animals.

use anyhow::{Context, Result};
use shared::world::WorldFile;
use std::path::Path;

/// What the map editor placed by hand, saved in the world's `area.json` as latitude/longitude so
/// it survives the world being re-centred.
#[derive(serde::Deserialize, Default)]
struct Placements {
    #[serde(default)]
    spawns: Vec<Spot>,
    #[serde(default)]
    vehicles: Vec<PlacedVehicleSpot>,
    #[serde(default)]
    items: Vec<PlacedItemSpot>,
    #[serde(default)]
    animals: Vec<PlacedAnimalSpot>,
}

#[derive(serde::Deserialize)]
struct Spot {
    lat: f64,
    lon: f64,
}

#[derive(serde::Deserialize)]
struct PlacedVehicleSpot {
    kind: u8,
    lat: f64,
    lon: f64,
    #[serde(default)]
    yaw: f32,
}

#[derive(serde::Deserialize)]
struct PlacedItemSpot {
    item: u8,
    #[serde(default = "one")]
    count: u8,
    lat: f64,
    lon: f64,
}

#[derive(serde::Deserialize)]
struct PlacedAnimalSpot {
    kind: u8,
    lat: f64,
    lon: f64,
    /// How many in the herd.
    #[serde(default = "herd")]
    count: u8,
}

fn herd() -> u8 {
    4
}

fn one() -> u8 {
    1
}

/// Replaces the world's spawn points with the editor's, if it placed any, and records the placed
/// vehicles, items and animals for the mechanics. Anything outside the world's tiles is dropped. No file
/// means nothing was placed; one that does not read is an error, as a scenario that does not is, rather
/// than a world quietly missing what was placed in it.
pub fn apply(world: &mut WorldFile, path: &Path) -> Result<()> {
    let Ok(text) = std::fs::read_to_string(path) else { return Ok(()) };
    let placed: Placements = serde_json::from_str(&text).with_context(|| format!("reading {}", path.display()))?;
    let frame = world.frame;
    let locate = |world: &WorldFile, lat: f64, lon: f64| {
        let [x, z] = frame.project(lat, lon);
        let at = [(x * 100.0).round() as i32, (z * 100.0).round() as i32];
        world.is_inside(at[0], at[1]).then_some(at)
    };
    let spawns: Vec<[i32; 2]> = placed.spawns.iter().filter_map(|s| locate(world, s.lat, s.lon)).collect();
    if !spawns.is_empty() {
        world.spawns = spawns;
    }
    world.placed_vehicles = placed
        .vehicles
        .iter()
        .filter_map(|v| locate(world, v.lat, v.lon).map(|at| shared::world::PlacedVehicle { kind: v.kind, at, yaw: v.yaw }))
        .collect();
    world.placed_items = placed
        .items
        .iter()
        .filter_map(|i| locate(world, i.lat, i.lon).map(|at| shared::world::PlacedItem { item: i.item, count: i.count.max(1), at }))
        .collect();
    world.placed_animals = placed
        .animals
        .iter()
        .filter_map(|a| locate(world, a.lat, a.lon).map(|at| shared::world::PlacedAnimal { kind: a.kind, at, count: a.count.max(1) }))
        .collect();
    tracing::info!(spawns = world.spawns.len(), vehicles = world.placed_vehicles.len(), items = world.placed_items.len(), animals = world.placed_animals.len(), "editor placements applied");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placed_animals_read_as_the_editor_writes_them_with_a_herd_of_four_by_default() {
        let text = r#"{"animals":[{"kind":20,"lat":63.82,"lon":20.29,"count":6},{"kind":21,"lat":63.8,"lon":20.2}]}"#;
        let placed: Placements = serde_json::from_str(text).unwrap();
        let [a, b] = &placed.animals[..] else { panic!("two herds") };
        assert_eq!((a.kind, a.count), (20, 6));
        assert_eq!((b.kind, b.count), (21, 4));
    }
}
