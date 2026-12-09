//! The world's files, models and sounds fetched from the server a native client joins (QUEST.md's
//! "Fetching the world"), into a mirror of them on the client's own disk, which it then plays from
//! as from files pushed to it. The server lists what it hands out, with each file's hash, at
//! `/files.json` (`shared::files`); a file already in the mirror with that hash is kept, so only
//! what changed is fetched again.
//!
//! The mirror holds the world's files under `world/`, where a `world::DirSource` reads them, and
//! `models/` and `sfx/` beside it.

use anyhow::{Context, Result, anyhow, bail};
use shared::files::{ASSET_FILES, FILES_PATH, Files, Listed};
use shared::world::world_hash;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::Duration;
use wtransport::tls::rustls;

/// How many files are fetched at once.
const FETCHING: usize = 4;
/// How long the server has to answer before it is given up on, seconds.
const CONNECT: u64 = 5;
/// How long one file may take to arrive, seconds.
const FETCH: u64 = 120;

/// How far a sync has got.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    /// Files looked at, of `files`.
    pub done: usize,
    pub files: usize,
    /// Files fetched so far, and their bytes.
    pub fetched: usize,
    pub bytes: u64,
}

/// What a sync did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Synced {
    /// Files listed, and those of them fetched because the mirror lacked them or had another.
    pub files: usize,
    pub fetched: usize,
    /// The bytes fetched.
    pub bytes: u64,
    /// Files left from an earlier list that the server no longer hands out, removed.
    pub removed: usize,
    /// The server could not be reached, and the mirror is played as it was last synced.
    pub offline: bool,
}

/// Where a file the server lists at `path` is kept in the mirror `into`.
pub fn kept_at(into: &Path, path: &str) -> PathBuf {
    if ASSET_FILES.iter().any(|(dir, _)| path.starts_with(dir)) { into.join(path) } else { into.join("world").join(path) }
}

/// The world's directory in the mirror `into`, for a `world::DirSource`.
pub fn world_dir(into: &Path) -> PathBuf {
    into.join("world")
}

/// An HTTP client checking certificates against Mozilla's roots, built in, as the session does: on
/// the headset rustls does not find Android's own.
fn client() -> Result<reqwest::blocking::Client> {
    let roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    let tls = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(reqwest::blocking::Client::builder()
        .tls_backend_preconfigured(tls)
        .connect_timeout(Duration::from_secs(CONNECT))
        .timeout(Duration::from_secs(FETCH))
        .build()?)
}

/// Brings the mirror `into` up to what the server at `base` (`https://host/`, or a development
/// server's `http://host:port/`, ending in `/`) hands out, calling `progress` as files are looked
/// at and fetched. A server that cannot be reached leaves a mirror synced before as it is, which
/// is then played (`Synced::offline`); the server's `welcome` refuses it if its world has changed.
/// Blocks: call it off any async runtime.
///
/// # Errors
///
/// Fails if a file cannot be fetched or written, or one arrives that does not match its hash, or
/// the server cannot be reached and there is no mirror.
pub fn sync(base: &str, into: &Path, mut progress: impl FnMut(&Progress)) -> Result<Synced> {
    let client = client()?;
    let kept_list = into.join(FILES_PATH);
    let listed: Files = match client.get(format!("{base}{FILES_PATH}")).send().and_then(reqwest::blocking::Response::error_for_status).and_then(reqwest::blocking::Response::bytes) {
        Ok(bytes) => serde_json::from_slice(&bytes).with_context(|| format!("decoding {base}{FILES_PATH}"))?,
        Err(error) => {
            let Some(kept) = std::fs::read(&kept_list).ok().and_then(|bytes| serde_json::from_slice::<Files>(&bytes).ok()) else {
                return Err(anyhow!(error).context(format!("fetching {base}{FILES_PATH}, with nothing fetched before")));
            };
            if let Some(missing) = kept.files.iter().find(|file| !kept_at(into, &file.path).is_file()) {
                bail!("{base} cannot be reached ({error}), and {} was never fetched", missing.path);
            }
            return Ok(Synced { files: kept.files.len(), offline: true, ..Synced::default() });
        }
    };

    // Each file is looked at by one of a few threads, which keeps it if the mirror has it with its
    // hash and otherwise fetches it; the threads tell this one what they did.
    let next = AtomicUsize::new(0);
    let (told, telling) = mpsc::channel::<Result<Option<u64>>>();
    let mut synced = Synced { files: listed.files.len(), ..Synced::default() };
    let mut seen = Progress { files: listed.files.len(), ..Progress::default() };
    std::thread::scope(|scope| -> Result<()> {
        for _ in 0..FETCHING {
            let (told, next, client, files) = (told.clone(), &next, &client, &listed.files);
            scope.spawn(move || {
                while let Some(file) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let outcome = bring(client, base, into, file);
                    let failed = outcome.is_err();
                    if told.send(outcome).is_err() || failed {
                        break;
                    }
                }
            });
        }
        drop(told);
        for outcome in telling {
            match outcome {
                Ok(fetched) => {
                    seen.done += 1;
                    if let Some(bytes) = fetched {
                        seen.fetched += 1;
                        seen.bytes += bytes;
                    }
                    progress(&seen);
                }
                Err(error) => {
                    // The others stop at their next file.
                    next.store(listed.files.len(), Ordering::Relaxed);
                    return Err(error);
                }
            }
        }
        Ok(())
    })?;
    if seen.done < listed.files.len() {
        bail!("{} of {} files were looked at", seen.done, listed.files.len());
    }
    (synced.fetched, synced.bytes) = (seen.fetched, seen.bytes);

    // What an earlier list had that this one does not goes, then the list is kept as synced.
    if let Some(earlier) = std::fs::read(&kept_list).ok().and_then(|bytes| serde_json::from_slice::<Files>(&bytes).ok()) {
        for file in earlier.files.iter().filter(|file| !listed.files.iter().any(|now| now.path == file.path)) {
            if std::fs::remove_file(kept_at(into, &file.path)).is_ok() {
                synced.removed += 1;
            }
        }
    }
    std::fs::write(&kept_list, serde_json::to_vec(&listed)?).with_context(|| format!("writing {}", kept_list.display()))?;
    Ok(synced)
}

/// Keeps `file` if the mirror has it with its hash, and fetches it otherwise: the bytes fetched,
/// or `None` for a file kept. It is written beside where it goes and moved there once whole, so a
/// fetch cut short leaves nothing that looks kept.
fn bring(client: &reqwest::blocking::Client, base: &str, into: &Path, file: &Listed) -> Result<Option<u64>> {
    let to = kept_at(into, &file.path);
    if let Ok(bytes) = std::fs::read(&to)
        && bytes.len() as u64 == file.size
        && world_hash(&bytes) == file.hash
    {
        return Ok(None);
    }
    // The hash in the query names the content, so the live server lets it be kept for good.
    let url = format!("{base}{}?h={:08x}", file.path, file.hash);
    let bytes = client.get(&url).send().and_then(reqwest::blocking::Response::error_for_status).and_then(reqwest::blocking::Response::bytes).with_context(|| format!("fetching {url}"))?;
    if world_hash(&bytes) != file.hash {
        bail!("{url} does not match its hash");
    }
    let dir = to.parent().context("a file with no directory")?;
    std::fs::create_dir_all(dir).with_context(|| format!("making {}", dir.display()))?;
    let part = to.with_extension("part");
    std::fs::write(&part, &bytes).with_context(|| format!("writing {}", part.display()))?;
    std::fs::rename(&part, &to).with_context(|| format!("moving {} into place", to.display()))?;
    Ok(Some(bytes.len() as u64))
}

#[cfg(test)]
mod tests {
    use super::kept_at;
    use std::path::Path;

    #[test]
    fn the_worlds_files_are_kept_under_world_and_the_models_and_sounds_beside_it() {
        let into = Path::new("/m");
        assert_eq!(kept_at(into, "world.msgpack"), Path::new("/m/world/world.msgpack"));
        assert_eq!(kept_at(into, "tiles/3_4.msgpack"), Path::new("/m/world/tiles/3_4.msgpack"));
        assert_eq!(kept_at(into, "maptiles/2/1_3.webp"), Path::new("/m/world/maptiles/2/1_3.webp"));
        assert_eq!(kept_at(into, "models/player.glb"), Path::new("/m/models/player.glb"));
        assert_eq!(kept_at(into, "sfx/rifle_1.m4a"), Path::new("/m/sfx/rifle_1.m4a"));
    }
}
