//! Works out `sim::RULES`, the hash of the rules of the game as this build has them: the source of
//! `shared` (the tables, the constants, the wire) and of `sim` (the physics), and the versions of the
//! physics libraries. The server names it in `welcome`, and a native client that was built from other
//! rules does not play on, since it would predict against them and be corrected all the time.

use std::fs;
use std::path::{Path, PathBuf};

/// The libraries the physics is made of, whose versions `Cargo.lock` pins.
const LIBRARIES: [&str; 3] = ["rapier3d", "parry3d", "nalgebra"];

/// FNV-1a, carried on from `hash`.
fn fnv(hash: u32, bytes: &[u8]) -> u32 {
    bytes.iter().fold(hash, |hash, &byte| (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193))
}

/// Every Rust file under `dir` but the tests' own (`tests.rs`, `tests_hits.rs`), which change no rule.
fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap_or_else(|error| panic!("reading {}: {error}", dir.display())) {
        let path = entry.expect("a directory entry").path();
        let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default().to_owned();
        if path.is_dir() {
            sources(&path, out);
        } else if name.ends_with(".rs") && !name.starts_with("tests") {
            out.push(path);
        }
    }
}

fn main() {
    let crates = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("the crate's directory")).join("..");
    let mut files = Vec::new();
    for name in ["shared", "sim"] {
        let dir = crates.join(name).join("src");
        println!("cargo:rerun-if-changed={}", dir.display());
        sources(&dir, &mut files);
    }
    let mut named: Vec<(String, PathBuf)> = files.into_iter().map(|path| (path.strip_prefix(&crates).expect("under crates/").to_string_lossy().replace('\\', "/"), path)).collect();
    named.sort();
    let mut hash = 0x811c_9dc5u32;
    for (name, path) in &named {
        hash = fnv(hash, name.as_bytes());
        hash = fnv(hash, &fs::read(path).unwrap_or_else(|error| panic!("reading {name}: {error}")));
    }

    let lock = crates.join("../Cargo.lock");
    println!("cargo:rerun-if-changed={}", lock.display());
    let lock = fs::read_to_string(&lock).expect("the workspace's Cargo.lock");
    let lines: Vec<&str> = lock.lines().collect();
    for library in LIBRARIES {
        let name = format!("name = \"{library}\"");
        let at = lines.iter().position(|line| *line == name).unwrap_or_else(|| panic!("{library} is not in Cargo.lock"));
        hash = fnv(hash, lines[at].as_bytes());
        hash = fnv(hash, lines[at + 1].as_bytes());
    }

    let out = PathBuf::from(std::env::var("OUT_DIR").expect("the build's output directory")).join("rules.rs");
    fs::write(out, format!("{hash}")).expect("writing the rules' hash");
}
