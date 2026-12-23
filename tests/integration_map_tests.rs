//! The map: addresses of people and organisations, photos, and the background.

use axum::http::StatusCode;
use serde_json::{json, Value};
use tower::util::ServiceExt;
use uuid::Uuid;
use wiremock::matchers::{method, path, query_param_contains};
use wiremock::{Mock, MockServer, ResponseTemplate};

use readur::config::MediaConfig;
use readur::test_utils::{TestConfigBuilder, TestContext};

struct Map {
    ctx: TestContext,
    token: String,
    _files: tempfile::TempDir,
}

impl Map {
    /// With the background and the geocoder at `server`, or without either.
    async fn new(server: Option<&MockServer>) -> Self {
        let files = tempfile::tempdir().unwrap();
        let media = MediaConfig {
            tile_url: server.map(|s| format!("{}/{{z}}/{{x}}/{{y}}.png", s.uri())),
            geocoder_url: server.map(MockServer::uri),
            ..MediaConfig::offline()
        };
        let config = TestConfigBuilder::default()
            .with_upload_path(files.path().to_str().unwrap())
            .with_media(media);
        let ctx = TestContext::with_config(config).await;
        let auth = ctx.auth_helper();
        let admin = auth.create_admin_user().await;
        let token = auth.login_user(&admin.username, &admin.password).await;
        Self {
            ctx,
            token,
            _files: files,
        }
    }

    async fn send(&self, method: &str, uri: &str, body: Value) -> (StatusCode, Vec<u8>) {
        let request = axum::http::Request::builder()
            .method(method)
            .uri(uri)
            .header("authorization", format!("Bearer {}", self.token))
            .header("content-type", "application/json")
            .body(axum::body::Body::from(body.to_string()))
            .unwrap();
        let response = self.ctx.app().clone().oneshot(request).await.unwrap();
        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX);
        (status, body.await.unwrap().to_vec())
    }

    async fn get(&self, uri: &str) -> Value {
        let (status, body) = self.send("GET", uri, Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
        serde_json::from_slice(&body).unwrap()
    }

    async fn party(&self, kind: &str, name: &str, facts: Value) -> Uuid {
        let body = json!({ "kind": kind, "name": name, "facts": facts });
        let (status, body) = self.send("POST", "/api/parties", body).await;
        assert!(status.is_success(), "{}", String::from_utf8_lossy(&body));
        let party: Value = serde_json::from_slice(&body).unwrap();
        party["id"].as_str().unwrap().parse().unwrap()
    }

    async fn pin(&self, body: Value) -> StatusCode {
        self.send("PUT", "/api/map/pins", body).await.0
    }
}

/// The placed addresses as (field, precision), in the order given.
fn placed(answer: &Value) -> Vec<(&str, &str)> {
    let places = answer["places"].as_array().unwrap().iter();
    places
        .map(|p| {
            (
                p["field"].as_str().unwrap(),
                p["precision"].as_str().unwrap(),
            )
        })
        .collect()
}

fn near(place: &Value, lat: f64, lon: f64) -> bool {
    (place["lat"].as_f64().unwrap() - lat).abs() < 0.2
        && (place["lon"].as_f64().unwrap() - lon).abs() < 0.2
}

#[tokio::test]
async fn addresses_are_placed_without_asking_anybody() {
    let map = Map::new(None).await;
    let mai = map
        .party(
            "person",
            "Mai",
            json!([
                { "field": "address.current", "value": "12 Tràng Tiền, phường Hoàn Kiếm, Hà Nội" },
                { "field": "address.geo", "value": "16.0678, 108.2208" },
                { "field": "birth.place", "value": "Huế" },
                { "field": "address.work", "value": "Nhà chú Ba" },
            ]),
        )
        .await;
    map.party("organization", "Ngân hàng ACB", json!([
        { "field": "address.head_office", "value": "442 Nguyễn Thị Minh Khai, Thành phố Hồ Chí Minh" },
    ]))
    .await;

    let all = map.get("/api/map/places").await;
    assert_eq!(
        placed(&all),
        [
            ("address.current", "town"),
            ("address.geo", "exact"),
            ("birth.place", "region"),
            ("address.head_office", "region")
        ]
    );
    let places = all["places"].as_array().unwrap();
    assert!(near(&places[0], 21.02, 105.85), "{}", places[0]);
    assert!(near(&places[2], 16.46, 107.59), "{}", places[2]);
    assert!(near(&places[3], 10.8, 106.7), "{}", places[3]);
    assert_eq!(all["unplaced"][0]["address"], "Nhà chú Ba");

    let people = map.get("/api/map/places?kind=person").await;
    assert_eq!(people["places"].as_array().unwrap().len(), 3);
    let hers = map.get(&format!("/api/map/places?party_id={mai}")).await;
    assert_eq!(hers["places"], people["places"]);

    // By hand, for every record with the address however it is written.
    let at = json!({ "lat": 10.5, "lon": 105.1 });
    assert_eq!(
        map.pin(json!({ "address": "nhà chú  Ba.", "position": at }))
            .await,
        StatusCode::NO_CONTENT
    );
    let all = map.get("/api/map/places").await;
    assert_eq!(all["unplaced"], json!([]));
    let pinned = all["places"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["pinned"] == true)
        .unwrap();
    assert_eq!(
        (&pinned["lat"], &pinned["precision"]),
        (&json!(10.5), &json!("exact"))
    );
    assert_eq!(
        map.pin(json!({ "address": "Nhà chú Ba", "position": null }))
            .await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        map.get("/api/map/places").await["unplaced"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    for wrong in [
        json!({ "address": " , ", "position": at }),
        json!({ "address": "Huế", "position": { "lat": 100, "lon": 0 } }),
    ] {
        assert_eq!(map.pin(wrong).await, StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn exact_positions_are_asked_for_once_and_kept() {
    let server = MockServer::start().await;
    for (street, lat, rank) in [("Tràng Tiền", "21.0251", 30), ("Hàng Bài", "21.0221", 26)] {
        let name = format!("{street}, Hà Nội, Việt Nam");
        let answer =
            json!([{ "lat": lat, "lon": "105.8532", "place_rank": rank, "display_name": name }]);
        Mock::given(method("GET"))
            .and(path("/search"))
            .and(query_param_contains("q", street))
            .respond_with(ResponseTemplate::new(200).set_body_json(answer))
            .expect(1)
            .mount(&server)
            .await;
    }
    let map = Map::new(Some(&server)).await;
    map.party(
        "person",
        "Mai",
        json!([
            { "field": "address.current", "value": "12 Tràng Tiền, Hoàn Kiếm, Hà Nội" },
            { "field": "address.work", "value": "25 Hàng Bài, Hoàn Kiếm, Hà Nội" },
        ]),
    )
    .await;
    let first = map.get("/api/map/places").await;
    assert_eq!(
        placed(&first),
        [("address.current", "town"), ("address.work", "town")]
    );
    let mut now = first;
    for _ in 0..50 {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        now = map.get("/api/map/places").await;
        if now["places"][1]["precision"] != "town" {
            break;
        }
    }
    assert_eq!(
        placed(&now),
        [("address.current", "exact"), ("address.work", "street")]
    );
    let house = &now["places"][0];
    assert_eq!(
        (&house["lat"], &house["pinned"]),
        (&json!(21.0251), &json!(false))
    );
}

#[tokio::test]
async fn places_are_found_by_name_and_coordinates() {
    let map = Map::new(None).await;
    let found = map.get("/api/map/search?query=da%20nang").await;
    assert!(near(&found[0], 16.07, 108.2), "{found}");
    let found = map.get("/api/map/search?query=16.0678,%20108.2208").await;
    assert_eq!(found[0]["lat"], 16.0678);
    assert_eq!(map.get("/api/map/search?query=xyzzy").await, json!([]));
}

#[tokio::test]
async fn the_background_comes_through_the_server_and_is_kept() {
    let server = MockServer::start().await;
    let png = b"\x89PNG\r\n\x1a\n a tile".to_vec();
    Mock::given(path("/3/6/3.png"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(png.clone()))
        .expect(1)
        .mount(&server)
        .await;
    let map = Map::new(Some(&server)).await;
    assert_eq!(map.get("/api/map/config").await["background"], true);
    for _ in 0..2 {
        let (status, tile) = map.send("GET", "/api/map/tiles/3/6/3", Value::Null).await;
        assert_eq!((status, tile), (StatusCode::OK, png.clone()));
    }
    // There is no ninth column among eight, and the server has no such tile.
    for uri in ["/api/map/tiles/3/8/3", "/api/map/tiles/3/1/1"] {
        let (status, _) = map.send("GET", uri, Value::Null).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
    }

    let plain = Map::new(None).await;
    assert_eq!(plain.get("/api/map/config").await["background"], false);
    let (status, _) = plain.send("GET", "/api/map/tiles/3/6/3", Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn photos_close_together_are_one_mark() {
    let map = Map::new(None).await;
    let owner: Uuid = sqlx::query_scalar("SELECT id FROM users LIMIT 1")
        .fetch_one(&map.ctx.state().db.pool)
        .await
        .unwrap();
    for (lat, lon) in [
        (21.0287, 105.8523),
        (21.0290, 105.8530),
        (10.7769, 106.7009),
    ] {
        let mut doc = readur::test_utils::document_helpers::create_test_document(owner);
        doc.mime_type = "image/jpeg".into();
        doc.file_hash = Some(Uuid::new_v4().simple().to_string());
        let doc = map.ctx.state().db.create_document(doc).await.unwrap();
        sqlx::query("UPDATE photos SET lat = $2, lon = $3 WHERE document_id = $1")
            .bind(doc.id)
            .bind(lat)
            .bind(lon)
            .execute(&map.ctx.state().db.pool)
            .await
            .unwrap();
    }
    let counts = |answer: Value| -> Vec<i64> {
        let marks = answer.as_array().unwrap().iter();
        marks.map(|m| m["count"].as_i64().unwrap()).collect()
    };
    assert_eq!(counts(map.get("/api/map/photos?zoom=0").await), [3]);
    assert_eq!(counts(map.get("/api/map/photos?zoom=8").await), [2, 1]);
    assert_eq!(counts(map.get("/api/map/photos?zoom=19").await), [1, 1, 1]);
    let hanoi = "/api/map/photos?zoom=8&bounds=105,20,106.5,22";
    assert_eq!(counts(map.get(hanoi).await), [2]);
}
