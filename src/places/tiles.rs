//! The map's background. The server fetches the pictures and keeps them, so the browser talks to
//! nobody else and whoever serves the map sees one visitor.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, SystemTime};

use anyhow::{bail, Context, Result};
use tokio::sync::Semaphore;
use tracing::{debug, warn};
use uuid::Uuid;

use crate::utils::outbound;

pub const MAX_ZOOM: u8 = 19;
/// How long a kept picture is used without asking again. Tile servers ask for a week or more.
const FRESH: Duration = Duration::from_secs(30 * 24 * 3600);
/// A picture nobody asked for again by then is thrown away.
const STALE: Duration = Duration::from_secs(120 * 24 * 3600);
/// Room for the kept pictures: some 50,000.
const MAX_CACHE_BYTES: u64 = 1024 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(20);
const MAX_BYTES: usize = 2 * 1024 * 1024;

/// Public tile servers allow few connections at once.
static CONNECTIONS: Semaphore = Semaphore::const_new(4);

/// Every request to a map service names the program, as their rules ask, and nothing about who
/// runs it.
pub(super) static CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
    outbound::client_builder()
        .user_agent(concat!("Readur/", env!("CARGO_PKG_VERSION")))
        .timeout(TIMEOUT)
        .build()
        .expect("a client with these options")
});

/// One square of the map.
#[derive(Debug, Clone, Copy)]
pub struct Tile {
    pub z: u8,
    pub x: u32,
    pub y: u32,
}

impl Tile {
    /// `None` for a square that is not on the map.
    pub fn new(z: u8, x: u32, y: u32) -> Option<Self> {
        (z <= MAX_ZOOM && x < 1 << z && y < 1 << z).then_some(Self { z, x, y })
    }

    fn url(self, pattern: &str) -> String {
        pattern
            .replace("{s}", "a")
            .replace("{z}", &self.z.to_string())
            .replace("{x}", &self.x.to_string())
            .replace("{y}", &self.y.to_string())
    }
}

/// The picture of a square: kept, or fetched and kept. An old one is better than none when the
/// server cannot be reached.
pub async fn tile(cache: &Path, pattern: &str, tile: Tile) -> Result<Vec<u8>> {
    let path = path(cache, pattern, tile);
    let kept = kept(&path).await;
    if let Some((picture, true)) = kept {
        return Ok(picture);
    }
    match fetch(&tile.url(pattern)).await {
        Ok(picture) => {
            if let Err(e) = keep(&path, &picture).await {
                debug!("Map tile not kept: {e}");
            }
            Ok(picture)
        }
        Err(e) => kept.map(|(picture, _)| picture).ok_or(e),
    }
}

/// Pictures of another map are kept apart.
fn path(cache: &Path, pattern: &str, tile: Tile) -> PathBuf {
    use sha2::{Digest, Sha256};
    let map = crate::utils::hash::to_hex(&Sha256::digest(pattern.as_bytes()));
    cache
        .join(&map[..12])
        .join(tile.z.to_string())
        .join(tile.x.to_string())
        .join(tile.y.to_string())
}

/// A kept picture, and whether it is recent.
async fn kept(path: &Path) -> Option<(Vec<u8>, bool)> {
    let picture = tokio::fs::read(path).await.ok()?;
    let made = tokio::fs::metadata(path).await.ok()?.modified().ok()?;
    let age = SystemTime::now().duration_since(made).unwrap_or_default();
    Some((picture, age < FRESH))
}

async fn keep(path: &Path, picture: &[u8]) -> Result<()> {
    let dir = path.parent().context("a tile lies in a directory")?;
    tokio::fs::create_dir_all(dir).await?;
    let part = path.with_extension(Uuid::new_v4().simple().to_string());
    tokio::fs::write(&part, picture).await?;
    Ok(tokio::fs::rename(&part, path).await?)
}

/// Keeps the kept pictures from filling the disk, once a day, forever.
pub async fn tidy(cache: PathBuf) {
    loop {
        let cache = cache.clone();
        match tokio::task::spawn_blocking(move || prune(&cache, MAX_CACHE_BYTES)).await {
            Ok(Ok(removed)) => debug!("{removed} map tiles removed"),
            Ok(Err(e)) => warn!("Old map tiles not removed: {e}"),
            Err(e) => warn!("Old map tiles not removed: {e}"),
        }
        tokio::time::sleep(Duration::from_secs(24 * 3600)).await;
    }
}

/// Removes pictures that are stale, then the oldest until the rest takes at most `room` bytes.
fn prune(cache: &Path, room: u64) -> std::io::Result<usize> {
    let mut files: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
    let mut dirs = vec![cache.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        if !dir.exists() {
            continue;
        }
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let about = entry.metadata()?;
            if about.is_dir() {
                dirs.push(entry.path());
            } else {
                files.push((about.modified()?, about.len(), entry.path()));
            }
        }
    }
    files.sort_by_key(|(made, ..)| std::cmp::Reverse(*made));
    let (mut taken, mut removed) = (0, 0);
    for (made, size, file) in files {
        taken += size;
        let age = SystemTime::now().duration_since(made).unwrap_or_default();
        if taken > room || age > STALE {
            std::fs::remove_file(file)?;
            removed += 1;
        }
    }
    Ok(removed)
}

async fn fetch(url: &str) -> Result<Vec<u8>> {
    let _turn = CONNECTIONS.acquire().await?;
    // `without_url`: the address may carry a key.
    let mut answer = CLIENT
        .get(url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(reqwest::Error::without_url)?;
    let mut picture = Vec::new();
    while let Some(part) = answer.chunk().await.map_err(reqwest::Error::without_url)? {
        picture.extend_from_slice(&part);
        if picture.len() > MAX_BYTES {
            bail!("the map tile is too large");
        }
    }
    if content_type(&picture).is_none() {
        bail!("the map server did not answer with a picture");
    }
    Ok(picture)
}

/// What kind of picture this is, `None` when it is none.
pub fn content_type(picture: &[u8]) -> Option<&'static str> {
    infer::get(picture)
        .map(|kind| kind.mime_type())
        .filter(|kind| matches!(*kind, "image/png" | "image/jpeg" | "image/webp"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::{matchers::path, Mock, MockServer, ResponseTemplate};

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n and the rest";

    #[test]
    fn squares_off_the_map_do_not_exist() {
        assert!(Tile::new(0, 0, 0).is_some());
        assert!(Tile::new(3, 7, 7).is_some());
        assert!(Tile::new(3, 8, 0).is_none());
        assert!(Tile::new(20, 0, 0).is_none());
    }

    #[tokio::test]
    async fn a_tile_is_fetched_once() {
        let server = MockServer::start().await;
        Mock::given(path("/5/25/14.png"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(PNG))
            .expect(1)
            .mount(&server)
            .await;
        let cache = tempfile::tempdir().unwrap();
        let pattern = format!("{}/{{z}}/{{x}}/{{y}}.png", server.uri());
        let hanoi = Tile::new(5, 25, 14).unwrap();
        for _ in 0..2 {
            assert_eq!(tile(cache.path(), &pattern, hanoi).await.unwrap(), PNG);
        }
    }

    #[tokio::test]
    async fn only_pictures_are_passed_on_and_an_old_one_beats_none() {
        let server = MockServer::start().await;
        Mock::given(path("/1/0/0.png"))
            .respond_with(ResponseTemplate::new(200).set_body_string("<html>blocked</html>"))
            .mount(&server)
            .await;
        let cache = tempfile::tempdir().unwrap();
        let pattern = format!("{}/{{z}}/{{x}}/{{y}}.png", server.uri());
        let wanted = Tile::new(1, 0, 0).unwrap();
        assert!(tile(cache.path(), &pattern, wanted).await.is_err());

        let file = super::path(cache.path(), &pattern, wanted);
        keep(&file, PNG).await.unwrap();
        let old = SystemTime::now() - FRESH * 2;
        std::fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(old)
            .unwrap();
        assert_eq!(tile(cache.path(), &pattern, wanted).await.unwrap(), PNG);
    }

    #[tokio::test]
    async fn a_key_in_the_address_stays_out_of_errors() {
        let error = fetch("http://127.0.0.1:1/tile?key=secret")
            .await
            .unwrap_err();
        assert!(!format!("{error:#}").contains("secret"));
    }

    #[test]
    fn old_pictures_go_first() {
        let cache = tempfile::tempdir().unwrap();
        let dir = cache.path().join("map/5");
        std::fs::create_dir_all(&dir).unwrap();
        for (name, days) in [("new", 0), ("older", 40), ("oldest", 80), ("stale", 200)] {
            std::fs::write(dir.join(name), [0; 100]).unwrap();
            let made = SystemTime::now() - Duration::from_secs(days * 24 * 3600);
            let file = std::fs::File::options().write(true).open(dir.join(name));
            file.unwrap().set_modified(made).unwrap();
        }
        let there = |name: &str| dir.join(name).exists();
        assert_eq!(prune(cache.path(), 1000).unwrap(), 1);
        assert!(there("oldest") && !there("stale"));
        assert_eq!(prune(cache.path(), 250).unwrap(), 1);
        assert!(there("new") && there("older") && !there("oldest"));
        assert_eq!(prune(&cache.path().join("missing"), 1).unwrap(), 0);
    }
}
