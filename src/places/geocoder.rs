//! Exact addresses from a Nominatim server, for those who set one up (`GEOCODER_URL`).

use std::time::Duration;

use anyhow::{Context, Result};
use serde::Deserialize;
use tokio::sync::Mutex;
use tokio::time::Instant;
use tracing::warn;
use uuid::Uuid;

use super::{coordinates, distance_km, is_position, locate, street, tiles::CLIENT, Precision};
use crate::db::Database;

/// The public server allows one question a second.
const PAUSE: Duration = Duration::from_millis(1100);
/// Addresses asked about in one go; the rest is asked about the next time the map is opened.
const MAX_ADDRESSES: usize = 200;

/// One round of questions at a time.
static ROUND: Mutex<()> = Mutex::const_new(());
/// When the server last answered.
static LAST: Mutex<Option<Instant>> = Mutex::const_new(None);

/// Nominatim's ranks go from 4 for countries to 30 for houses; these are the first of streets and
/// of what stands in them.
const STREET: u8 = 26;
const HOUSE: u8 = 28;
/// How far from the middle of its commune, and of its province, an address can be.
const TOWN_KM: f64 = 30.0;
const REGION_KM: f64 = 200.0;

#[derive(Deserialize)]
struct Hit {
    lat: String,
    lon: String,
    #[serde(default)]
    place_rank: u8,
    #[serde(default)]
    display_name: String,
}

/// A place the server found.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub lat: f64,
    pub lon: f64,
    /// Its whole address, as the server writes it.
    pub name: String,
    rank: u8,
}

impl Hit {
    fn found(self) -> Option<Found> {
        let (lat, lon) = (self.lat.parse().ok()?, self.lon.parse().ok()?);
        is_position(lat, lon).then_some(Found {
            lat,
            lon,
            name: self.display_name,
            rank: self.place_rank,
        })
    }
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
        .query(&[("q", address), ("format", "jsonv2"), ("limit", "3")])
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

async fn answers(server: &str, question: &str) -> Result<Vec<Found>> {
    // The address is somebody's home; it stays out of the log.
    let hits = hits(server, question)
        .await
        .map_err(reqwest::Error::without_url)?;
    Ok(hits.into_iter().filter_map(Hit::found).collect())
}

/// An address the way the server may know it better: only the street and the province there is
/// now, as communes and districts of before July 2025 are unknown to it.
fn shorter(address: &str) -> Option<String> {
    let (about, _) = locate(address)?;
    let province = about.region.unwrap_or(about.name);
    Some(format!("{}, {province}", street(address)?))
}

/// What the server knows by these words, for somebody to choose from.
pub async fn find(server: &str, words: &str) -> Result<Vec<Found>> {
    let found = answers(server, words).await?;
    match shorter(words).filter(|_| found.is_empty()) {
        Some(shorter) => answers(server, &shorter).await,
        None => Ok(found),
    }
}

/// Whether the server may know better than the tables where an address is, and the tables well
/// enough to tell a right answer from a wrong one.
pub fn is_worth_asking(address: &str) -> bool {
    coordinates(address).is_none() && shorter(address).is_some()
}

/// Where the house or street of an address is, with nobody looking at the answer: one that is far
/// from where the address says it is belongs to another street of that name.
async fn place(server: &str, address: &str) -> Result<Option<(f64, f64, Precision)>> {
    let Some((about, precision)) = locate(address) else {
        return Ok(None);
    };
    let most = match precision {
        Precision::Region => REGION_KM,
        _ => TOWN_KM,
    };
    let fits = |found: &Found| {
        found.rank >= STREET && distance_km((about.lat, about.lon), (found.lat, found.lon)) <= most
    };
    let mut found = answers(server, address).await?.into_iter().find(fits);
    if let (None, Some(shorter)) = (&found, shorter(address)) {
        found = answers(server, &shorter).await?.into_iter().find(fits);
    }
    Ok(found.map(|f| match f.rank {
        HOUSE.. => (f.lat, f.lon, Precision::Exact),
        _ => (f.lat, f.lon, Precision::Street),
    }))
}

/// Asks about `addresses` one after the other and remembers the answers. Does nothing while
/// another round is running.
pub async fn fill(db: Database, server: String, user_id: Uuid, addresses: Vec<String>) {
    let Ok(_round) = ROUND.try_lock() else {
        return;
    };
    let addresses = addresses.iter().take(MAX_ADDRESSES);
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
        let position = place(server, address).await.context("geocoder")?;
        db.keep_online_position(user_id, address, position).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use wiremock::{matchers::query_param, Mock, MockServer, ResponseTemplate};

    async fn knows(server: &MockServer, question: &str, answer: Value) {
        Mock::given(query_param("q", question))
            .respond_with(ResponseTemplate::new(200).set_body_json(answer))
            .mount(server)
            .await;
    }

    fn hit(lat: &str, lon: &str, rank: u8, name: &str) -> Value {
        json!({ "lat": lat, "lon": lon, "place_rank": rank, "display_name": name })
    }

    #[test]
    fn only_streets_and_buildings_in_a_known_place_are_asked_about() {
        for yes in [
            "12 Lý Thường Kiệt, Hà Nội",
            "Bệnh viện Bạch Mai, Hà Nội",
            "ngõ 5, phường 6, quận 10, TP. Hồ Chí Minh",
            "10 Downing Street, London",
        ] {
            assert!(is_worth_asking(yes), "{yes}");
        }
        for no in [
            "Hội An, Quảng Nam",
            "phường Thuận Hòa, thành phố Huế",
            "xã Kim Liên, huyện Nam Đàn, Nghệ An",
            "Quận 1, TP. Hồ Chí Minh",
            "làng Hạ, xứ Đông",
            "Hà Nội",
            "21.02, 105.85",
            "",
        ] {
            assert!(!is_worth_asking(no), "{no}");
        }
    }

    #[tokio::test]
    async fn an_answer_counts_when_it_is_where_the_address_says() {
        let server = MockServer::start().await;
        // Another street of that name first, then a town, then the street.
        let street = json!([
            hit("10.7761", "106.7017", 30, "in Hồ Chí Minh"),
            hit("21.0290", "105.8500", 12, "Hoàn Kiếm"),
            hit("21.0318", "105.8516", 26, "Phố Đinh Tiên Hoàng"),
        ]);
        let address = "69 Đinh Tiên Hoàng, Hoàn Kiếm, Hà Nội";
        knows(&server, address, street).await;
        assert_eq!(
            place(&server.uri(), address).await.unwrap(),
            Some((21.0318, 105.8516, Precision::Street))
        );

        // The server does not know wards and districts that are gone.
        let old = "12 Nguyễn Huệ, phường Bến Nghé, Quận 1, TP. Hồ Chí Minh";
        knows(&server, old, json!([])).await;
        let house = json!([hit("10.7743", "106.7036", 30, "12 Nguyễn Huệ")]);
        knows(&server, "12 Nguyễn Huệ, Hồ Chí Minh", house).await;
        assert_eq!(
            place(&server.uri(), old).await.unwrap(),
            Some((10.7743, 106.7036, Precision::Exact))
        );
        let shown = find(&server.uri(), old).await.unwrap();
        assert_eq!(shown[0].name, "12 Nguyễn Huệ");

        let nowhere = "1 Phố Không Có, Hà Nội";
        let abroad = json!([hit("39.38", "116.78", 30, "somewhere in China")]);
        knows(&server, nowhere, abroad).await;
        assert_eq!(place(&server.uri(), nowhere).await.unwrap(), None);
    }

    #[tokio::test]
    async fn one_question_a_second_and_addresses_stay_out_of_errors() {
        let server = MockServer::start().await;
        Mock::given(query_param("q", "%%"))
            .respond_with(ResponseTemplate::new(400))
            .mount(&server)
            .await;
        Mock::given(query_param("q", "bí mật"))
            .respond_with(ResponseTemplate::new(503))
            .mount(&server)
            .await;
        assert_eq!(find(&server.uri(), "%%").await.unwrap(), []);
        let started = Instant::now();
        assert_eq!(find(&server.uri(), "%%").await.unwrap(), []);
        assert!(started.elapsed() > PAUSE / 2);
        let error = find(&server.uri(), "bí mật").await.unwrap_err();
        assert!(!format!("{error:#}").contains("m%E1"), "{error:#}");
    }
}
