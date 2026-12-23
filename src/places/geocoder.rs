//! Exact addresses from a Nominatim server, for those who set one up (`GEOCODER_URL`).

use std::time::Duration;

use anyhow::{Context, Result};
use serde::Deserialize;
use tokio::sync::Mutex;
use tokio::time::Instant;
use tracing::warn;
use uuid::Uuid;

use super::{is_position, tiles::CLIENT};
use crate::db::Database;

/// The public server allows one question a second.
const PAUSE: Duration = Duration::from_millis(1100);
/// Addresses asked about in one go; the rest is asked about the next time the map is opened.
const MAX_QUESTIONS: usize = 200;

/// One round of questions at a time.
static ROUND: Mutex<()> = Mutex::const_new(());
/// When the server last answered.
static LAST: Mutex<Option<Instant>> = Mutex::const_new(None);

#[derive(Deserialize)]
struct Hit {
    lat: String,
    lon: String,
}

/// Waits until the server may be asked, and asks it.
async fn ask(server: &str, address: &str) -> reqwest::Result<reqwest::Response> {
    let url = format!("{}/search", server.trim_end_matches('/'));
    let mut last = LAST.lock().await;
    if let Some(at) = *last {
        tokio::time::sleep_until(at + PAUSE).await;
    }
    let answer = CLIENT
        .get(url)
        .query(&[("q", address), ("format", "jsonv2"), ("limit", "1")])
        .send()
        .await;
    *last = Some(Instant::now());
    answer
}

/// What the server found; nothing when it cannot make sense of the address.
async fn hits(server: &str, address: &str) -> reqwest::Result<Vec<Hit>> {
    let answer = ask(server, address).await?;
    if matches!(answer.status().as_u16(), 400 | 404 | 414 | 422) {
        return Ok(Vec::new());
    }
    answer.error_for_status()?.json().await
}

/// Where the server says the address is; `None` when it does not know it.
pub async fn find(server: &str, address: &str) -> Result<Option<(f64, f64)>> {
    // The address is somebody's home; it stays out of the log.
    let hits = hits(server, address)
        .await
        .map_err(reqwest::Error::without_url)?;
    Ok(hits
        .first()
        .and_then(|hit| Some((hit.lat.parse().ok()?, hit.lon.parse().ok()?)))
        .filter(|(lat, lon)| is_position(*lat, *lon)))
}

/// Asks about `addresses` one after the other and remembers the answers. Does nothing while
/// another round is running.
pub async fn fill(db: Database, server: String, user_id: Uuid, addresses: Vec<String>) {
    let Ok(_round) = ROUND.try_lock() else {
        return;
    };
    let addresses = addresses.iter().take(MAX_QUESTIONS);
    if let Err(e) = keep_all(&db, &server, user_id, addresses).await {
        warn!("Looking up addresses stopped: {e:#}");
    }
}

async fn keep_all(
    db: &Database,
    server: &str,
    user_id: Uuid,
    addresses: impl Iterator<Item = &String>,
) -> Result<()> {
    for address in addresses {
        let found = find(server, address).await.context("geocoder")?;
        db.keep_online_position(user_id, address, found).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::{matchers::query_param, Mock, MockServer, ResponseTemplate};

    #[tokio::test]
    async fn the_first_hit_counts() {
        let server = MockServer::start().await;
        let hit = serde_json::json!([{ "lat": "21.0245", "lon": "105.8412", "display_name": "x" }]);
        Mock::given(query_param("q", "12 Lý Thường Kiệt, Hà Nội"))
            .respond_with(ResponseTemplate::new(200).set_body_json(hit))
            .mount(&server)
            .await;
        Mock::given(query_param("q", "nowhere"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([])))
            .mount(&server)
            .await;
        let found = find(&server.uri(), "12 Lý Thường Kiệt, Hà Nội").await;
        assert_eq!(found.unwrap(), Some((21.0245, 105.8412)));
        assert_eq!(find(&server.uri(), "nowhere").await.unwrap(), None);
        Mock::given(query_param("q", "%%"))
            .respond_with(ResponseTemplate::new(400))
            .mount(&server)
            .await;
        let started = Instant::now();
        assert_eq!(find(&server.uri(), "%%").await.unwrap(), None);
        assert!(started.elapsed() > PAUSE / 2, "one question a second");
        Mock::given(query_param("q", "bí mật"))
            .respond_with(ResponseTemplate::new(503))
            .mount(&server)
            .await;
        let error = find(&server.uri(), "bí mật").await.unwrap_err();
        assert!(!format!("{error:#}").contains("m%E1"), "{error:#}");
    }
}
