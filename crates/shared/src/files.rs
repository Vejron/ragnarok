//! What a native client (the Quest, QUEST.md's "Fetching the world") fetches from the server it
//! joins before it plays: the world's manifest, tiles and map tiles, and the models and sounds. The
//! server lists them at `FILES_PATH`, each with its hash, so the client keeps them and fetches again
//! only what changed.

use serde::{Deserialize, Serialize};

/// Where the server serves the list, from its root.
pub const FILES_PATH: &str = "files.json";

/// The world's files a native client fetches: these paths, and everything under the directories.
pub const WORLD_FILES: [&str; 3] = ["world.msgpack", "tiles/", "maptiles/"];

/// The directories of models and sounds, and what their files end in.
pub const ASSET_FILES: [(&str, &str); 2] = [("models/", ".glb"), ("sfx/", ".m4a")];

/// Whether `path` (from the server's root, with no leading `/`) is one a native client fetches.
pub fn fetched(path: &str) -> bool {
    !path.split('/').any(|part| part.is_empty() || part == "." || part == "..")
        && (WORLD_FILES.iter().any(|file| if file.ends_with('/') { path.starts_with(file) } else { path == *file })
            || ASSET_FILES.iter().any(|(dir, end)| path.strip_prefix(dir).is_some_and(|name| !name.contains('/') && name.ends_with(end))))
}

/// One file the server hands out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listed {
    /// Its path from the server's root, such as `tiles/3_4.msgpack` or `models/player.glb`.
    pub path: String,
    /// The FNV-1a hash of its bytes (`world::world_hash`), which the manifest uses for tiles too.
    pub hash: u32,
    /// Its length, bytes.
    pub size: u64,
}

/// Every file a native client fetches, sorted by path.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Files {
    pub files: Vec<Listed>,
}

#[cfg(test)]
mod tests {
    use super::fetched;

    #[test]
    fn the_world_models_and_sounds_are_fetched_and_nothing_else() {
        assert!(fetched("world.msgpack"));
        assert!(fetched("tiles/3_4.msgpack"));
        assert!(fetched("maptiles/index.json"));
        assert!(fetched("maptiles/2/1_3.webp"));
        assert!(fetched("models/player.glb"));
        assert!(fetched("sfx/rifle_1.m4a"));
        assert!(!fetched("area.json"));
        assert!(!fetched("scenario.json"));
        assert!(!fetched("models/player.glb.br"));
        assert!(!fetched("models/sub/player.glb"));
        assert!(!fetched("tiles/../area.json"));
        assert!(!fetched("index.html"));
    }
}
