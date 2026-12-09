//! The files a native client (the Quest, QUEST.md's "Fetching the world") fetches before it plays,
//! listed at `/files.json` with their hashes (`shared::files`). In production they are the client's
//! built files, served by the static route that serves the browser. A development server serves them
//! itself, from the world's directory and `client/public`, on the plain-HTTP port its certificate
//! hash is read from, so a headset on the same network can fetch them.

use anyhow::{Context, Result};
use salvo::fs::NamedFile;
use salvo::prelude::*;
use shared::files::{ASSET_FILES, Files, Listed, WORLD_FILES, fetched};
use shared::world::world_hash;
use std::path::{Path, PathBuf};

/// Lists the world's files under `world` and the models and sounds under `assets`, sorted by path.
pub fn list(world: &Path, assets: &Path) -> Result<Files> {
    let mut files = Vec::new();
    for file in WORLD_FILES {
        add(world, file.trim_end_matches('/'), &mut files)?;
    }
    for (dir, _) in ASSET_FILES {
        add(assets, dir.trim_end_matches('/'), &mut files)?;
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(Files { files })
}

/// Adds `path` under `root`, a file or every file under a directory, that a native client fetches.
/// One that is missing adds nothing: a world may have no map tiles.
fn add(root: &Path, path: &str, files: &mut Vec<Listed>) -> Result<()> {
    let full = root.join(path);
    if full.is_dir() {
        let mut entries: Vec<_> = std::fs::read_dir(&full).with_context(|| format!("listing {}", full.display()))?.collect::<Result<_, _>>()?;
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for entry in entries {
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else { continue };
            add(root, &format!("{path}/{name}"), files)?;
        }
    } else if full.is_file() && fetched(path) {
        let bytes = std::fs::read(&full).with_context(|| format!("reading {}", full.display()))?;
        files.push(Listed { path: path.to_owned(), hash: world_hash(&bytes), size: bytes.len() as u64 });
    }
    Ok(())
}

/// `/files.json`, made once at the start: what is served does not change while the server runs.
pub struct FileList(pub String);

impl FileList {
    pub fn new(files: &Files) -> Result<Self> {
        Ok(Self(serde_json::to_string(files)?))
    }
}

#[handler]
impl FileList {
    async fn handle(&self, res: &mut Response) {
        res.headers_mut().insert(salvo::http::header::CACHE_CONTROL, salvo::http::HeaderValue::from_static("no-cache"));
        res.render(Text::Json(self.0.clone()));
    }
}

/// A development server's files for a native client: the world's from its directory, the models and
/// sounds from `client/public`. Nothing else is served from either.
pub struct DevFiles {
    pub world: PathBuf,
    pub assets: PathBuf,
}

#[handler]
impl DevFiles {
    async fn handle(&self, req: &mut Request, res: &mut Response) {
        let path = req.uri().path().trim_start_matches('/').to_owned();
        if !fetched(&path) {
            res.status_code(StatusCode::NOT_FOUND);
            return;
        }
        let root = if ASSET_FILES.iter().any(|(dir, _)| path.starts_with(dir)) { &self.assets } else { &self.world };
        NamedFile::builder(root.join(&path)).send(req.headers(), res).await;
    }
}

#[cfg(test)]
mod tests {
    use super::list;
    use shared::world::Manifest;
    use std::path::Path;

    #[test]
    fn the_fixture_worlds_tiles_are_listed_with_the_manifests_hashes_beside_the_models() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let world = root.join("fixtures/world");
        let files = list(&world, &root.join("client/public")).unwrap();
        let manifest = Manifest::decode(&std::fs::read(world.join("world.msgpack")).unwrap()).unwrap();
        for tile in &manifest.tiles {
            let listed = files.files.iter().find(|file| file.path == tile.path()).unwrap_or_else(|| panic!("{} is not listed", tile.path()));
            assert_eq!(listed.hash, tile.hash, "{}", tile.path());
        }
        assert!(files.files.iter().any(|file| file.path == "world.msgpack"));
        assert!(files.files.iter().any(|file| file.path == "maptiles/index.json"));
        assert!(files.files.iter().any(|file| file.path == "models/player.glb"));
        assert!(files.files.iter().any(|file| file.path.starts_with("sfx/") && file.path.ends_with(".m4a")));
        assert!(!files.files.iter().any(|file| file.path.ends_with("CREDITS.md")));
        assert!(files.files.windows(2).all(|pair| pair[0].path < pair[1].path), "sorted by path");
    }
}
