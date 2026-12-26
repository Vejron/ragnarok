//! What redrawing a hurt building costs, replayed from what the client's look worker was asked while a
//! big house was shelled. Skipped unless asked for; the asks come from the client's destruction bench:
//!
//!   DEMOLITION_OUT=/tmp/cuts.json RAGNAROK_WORLD=$PWD/worlds/umea/world.msgpack cargo test --release -p server -- --ignored --nocapture demolition_cost
//!   cd client && BENCH=1 BENCH_WORLD=../worlds/umea BENCH_CUTS=/tmp/cuts.json BENCH_DUMP=/tmp/looks.json npx vitest run destruction.bench --silent=false
//!   LOOKS=/tmp/looks.json cargo test --release -p worldmesh -- --ignored --nocapture fracture_cost

use std::time::{Duration, Instant};

use serde_json::Value;

use super::facade::InsidePiece;
use super::fracture::{Cells, LookSoup, hurt, stages};
use super::{LookRange, Mesh, Style};

fn numbers(v: &Value) -> Vec<f64> {
    v.as_array().map_or(Vec::new(), |a| a.iter().map(|n| n.as_f64().unwrap()).collect())
}

/// A soup's bytes folded into one number (FNV-1a), to tell whether a change left the drawing the same.
fn checksum(soup: &LookSoup, into: &mut u64) {
    for stream in [&soup.positions, &soup.colors, &soup.custom, &soup.uvs] {
        for v in stream.iter() {
            for b in v.to_bits().to_le_bytes() {
                *into = (*into ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
            }
        }
    }
}

#[test]
#[ignore]
fn fracture_cost() {
    let Some(path) = std::env::var_os("LOOKS") else {
        eprintln!("LOOKS is not set: nothing to replay");
        return;
    };
    let dump: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let vertices: Vec<f32> = numbers(&dump["vertices"]).into_iter().map(|v| v as f32).collect();
    let triangles: Vec<u32> = numbers(&dump["triangles"]).into_iter().map(|v| v as u32).collect();
    let r = &dump["range"];
    let ints = |v: &Value| numbers(v).into_iter().map(|n| n as i32).collect::<Vec<i32>>();
    let front = ints(&r["front"]);
    let range = LookRange {
        first: 0,
        walls: r["walls"].as_u64().unwrap() as u32,
        roof: r["roof"].as_u64().unwrap() as u32,
        kind: r["kind"].as_u64().unwrap() as u8,
        front: [front[0] as i8, front[1] as i8],
        footprint: ints(&r["footprint"]),
        yards: shared::interior::yards_of(&ints(&r["yards"])),
    };
    let inside: Vec<InsidePiece> = ints(&r["inside"]).chunks_exact(10).map(|t| InsidePiece { poly: [0, 1, 2].map(|k| [0, 1, 2].map(|a| f64::from(t[k * 3 + a]) / 100.0)), kind: t[9] as u8 }).collect();
    let s = &dump["shell"];
    let origin = ints(&s["origin"]);
    let dims = numbers(&s["dims"]);
    let bytes = |v: &Value| numbers(v).into_iter().map(|n| n as u8).collect::<Vec<u8>>();
    let cells = Cells { origin: [origin[0], origin[1], origin[2]], dims: [dims[0] as usize, dims[1] as usize, dims[2] as usize], solid: bytes(&s["solid"]), roof: bytes(&s["roof"]) };
    let started = Instant::now();
    let building = hurt(&Mesh { vertices: &vertices, triangles: &triangles }, &range, inside, cells, super::Finish::Full);
    println!("building: {} look triangles, told in {:.2?}", triangles.len() / 3, started.elapsed());

    let rgb = |v: &Value| {
        let n = numbers(v);
        [n[0], n[1], n[2]]
    };
    let mut sum = 0xcbf2_9ce4_8422_2325u64;
    let (mut redraws, mut cuts, mut packs, mut packed_redraws) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut vertices_drawn = 0usize;
    stages::reset();
    // `REPEAT=n` replays them n times over, long enough to sample with a profiler.
    let repeat: usize = std::env::var("REPEAT").ok().and_then(|n| n.parse().ok()).unwrap_or(1);
    let asks = dump["asks"].as_array().unwrap();
    for ask in std::iter::repeat_n(asks, repeat).flatten() {
        let removed: Vec<usize> = numbers(&ask["removed"]).into_iter().map(|v| v as usize).collect();
        let dents: Vec<(usize, f64)> = numbers(&ask["dents"]).chunks_exact(2).map(|d| (d[0] as usize, d[1])).collect();
        let (wall, roof) = (rgb(&ask["wall"]), rgb(&ask["roof"]));
        let t = &ask["surfaces"];
        let f = |k: &str| t[k].as_f64().unwrap();
        let style = Style { wall: f("wall") as u8, roof: f("roof") as u8, seed: f("seed"), foot: f("foot"), plinth: f("plinth"), corners: f("corners") as u8, frame: rgb(&t["frame"]), door: rgb(&t["door"]) };
        let started = Instant::now();
        let soup = building.fracture(&removed, &dents, wall, roof, &style);
        redraws.push(started.elapsed());
        vertices_drawn += soup.positions.len() / 3;
        checksum(&soup, &mut sum);
        // The old way to the GPU's layout, the soup packed after, against writing it packed while drawing.
        let started = Instant::now();
        let after = crate::packed::pack_soup(&soup.positions, &soup.colors, &soup.custom, &soup.uvs);
        packs.push(started.elapsed());
        let started = Instant::now();
        let packed = building.fracture_packed(&removed, &dents, wall, roof, &style);
        packed_redraws.push(started.elapsed());
        assert!(packed.vertices == after.vertices && packed.bounds == after.bounds, "packed while drawn differs from packed after");
        for section in ask["sections"].as_array().unwrap() {
            let cells: Vec<usize> = numbers(&section["cells"]).into_iter().map(|v| v as usize).collect();
            let started = Instant::now();
            let soup = building.chunk(&cells, rgb(&section["pivot"]), wall, roof, &style);
            cuts.push(started.elapsed());
            checksum(&soup, &mut sum);
        }
    }
    let summary = |name: &str, values: &[Duration]| {
        let mut sorted = values.to_vec();
        sorted.sort();
        let total: Duration = values.iter().sum();
        let n = values.len().max(1) as u32;
        println!("{name:<10} avg {:>8.2?}, median {:>8.2?}, worst {:>8.2?} ({} calls)", total / n, sorted.get(sorted.len() / 2).copied().unwrap_or_default(), sorted.last().copied().unwrap_or_default(), values.len());
    };
    summary("fracture", &redraws);
    summary("pack_soup", &packs);
    summary("packed", &packed_redraws);
    summary("chunk", &cuts);
    println!("vertices per redraw: {}", vertices_drawn / redraws.len().max(1));
    // Each ask is drawn twice, as a soup and packed, so the stages count both.
    println!("stages of fracture, avg a redraw:");
    for (name, total) in stages::take() {
        println!("  {name:<12} {:>8.2?}", total / (redraws.len() + packed_redraws.len()).max(1) as u32);
    }
    println!("checksum {sum:016x}");
}
