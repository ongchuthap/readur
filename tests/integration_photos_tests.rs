//! The photo library: reading pictures, telling photos from papers, the people in them.

use axum::http::StatusCode;
use image::{Rgb, RgbImage};
use serde_json::{json, Value};
use tower::util::ServiceExt;
use uuid::Uuid;

use readur::db::photos::{PhotoJob, PhotoRead};
use readur::ingestion::document_ingestion::{
    DeduplicationPolicy, DocumentIngestionRequest, DocumentIngestionService, IngestionResult,
};
use readur::photos::exif::samples;
use readur::photos::faces::{groups::DIMENSIONS, Embedding, Face};
use readur::photos::worker::Worker;
use readur::test_utils::{TestConfigBuilder, TestContext};

struct Library {
    ctx: TestContext,
    user: Uuid,
    token: String,
    files: tempfile::TempDir,
}

impl Library {
    async fn new() -> Self {
        let files = tempfile::tempdir().unwrap();
        let config = TestConfigBuilder::default().with_upload_path(files.path().to_str().unwrap());
        let ctx = TestContext::with_config(config).await;
        let auth = ctx.auth_helper();
        let admin = auth.create_admin_user().await;
        let token = auth.login_user(&admin.username, &admin.password).await;
        Self {
            ctx,
            user: admin.user_response.id,
            token,
            files,
        }
    }

    async fn raw(&self, method: &str, uri: &str, body: Value) -> (StatusCode, String, Vec<u8>) {
        let request = axum::http::Request::builder()
            .method(method)
            .uri(uri)
            .header("authorization", format!("Bearer {}", self.token))
            .header("content-type", "application/json")
            .body(axum::body::Body::from(body.to_string()))
            .unwrap();
        let response = self.ctx.app().clone().oneshot(request).await.unwrap();
        let status = response.status();
        let kind = response.headers().get("content-type");
        let kind = kind.map(|k| k.to_str().unwrap().to_string());
        let body = axum::body::to_bytes(response.into_body(), usize::MAX);
        (
            status,
            kind.unwrap_or_default(),
            body.await.unwrap().to_vec(),
        )
    }

    async fn call(&self, method: &str, uri: &str, body: Value) -> (StatusCode, Value) {
        let (status, _, body) = self.raw(method, uri, body).await;
        (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
    }

    async fn ok(&self, method: &str, uri: &str, body: Value) -> Value {
        let (status, answer) = self.call(method, uri, body).await;
        assert!(status.is_success(), "{method} {uri}: {status} {answer}");
        answer
    }

    async fn get(&self, uri: &str) -> Value {
        self.ok("GET", uri, Value::Null).await
    }

    async fn status_of(&self, method: &str, uri: &str, body: Value) -> StatusCode {
        self.call(method, uri, body).await.0
    }

    async fn add(&self, name: &str, data: &[u8]) -> Uuid {
        let state = self.ctx.state();
        let service =
            DocumentIngestionService::new(state.db.clone(), (*state.file_service).clone());
        let request = DocumentIngestionRequest {
            filename: name.into(),
            original_filename: name.into(),
            file_data: data.to_vec(),
            mime_type: "image/jpeg".into(),
            user_id: self.user,
            deduplication_policy: DeduplicationPolicy::ReturnExisting,
            source_type: None,
            source_id: None,
            original_created_at: None,
            original_modified_at: None,
            source_path: None,
            file_permissions: None,
            file_owner: None,
            file_group: None,
            source_metadata: None,
        };
        match service.ingest_document(request).await.unwrap() {
            IngestionResult::Created(document) => document.id,
            other => panic!("expected a new document, got {other:?}"),
        }
    }

    /// Reads every waiting picture, without face models.
    async fn read_all(&self) {
        let state = self.ctx.state();
        let worker = Worker::new(
            state.db.clone(),
            (*state.file_service).clone(),
            self.files.path().join("no-models"),
        );
        while worker.drain_once().await.unwrap() > 0 {}
    }

    /// Stores the text OCR found.
    async fn set_text(&self, id: Uuid, words: usize) {
        sqlx::query("UPDATE documents SET ocr_text = $2, ocr_word_count = $3, ocr_status = 'completed' WHERE id = $1")
            .bind(id)
            .bind(vec!["chữ"; words].join(" "))
            .bind(words as i32)
            .execute(&self.ctx.state().db.pool)
            .await
            .unwrap();
        let db = &self.ctx.state().db;
        db.settle_photo_kind(id).await.unwrap();
    }

    /// A photo with these faces in it, found at made-up places.
    async fn photo_of(&self, faces: &[Embedding]) -> Uuid {
        let id = self
            .add(
                &format!("{}.jpg", Uuid::new_v4()),
                &jpeg(&scene(Uuid::new_v4().as_bytes()[0])),
            )
            .await;
        self.find_faces(id, faces).await;
        id
    }

    async fn find_faces(&self, id: Uuid, faces: &[Embedding]) {
        let job = PhotoJob {
            document_id: id,
            user_id: self.user,
            name: "x.jpg".into(),
            file_path: String::new(),
            attempts: 1,
            wants_faces: true,
            said_photo: false,
            file_time: chrono::Utc::now(),
        };
        let faces = faces.iter().enumerate().map(|(i, embedding)| Face {
            score: 0.9,
            area: [0.1 + 0.2 * i as f32, 0.2, 0.1, 0.2],
            embedding: embedding.clone(),
        });
        let read = PhotoRead {
            taken_at: "2024-05-15T14:30:22".parse().unwrap(),
            taken_from: "file",
            width: 640,
            height: 480,
            position: None,
            place: None,
            camera: None,
            details: json!({}),
            looks_like_paper: false,
            faces: Some(faces.collect()),
        };
        self.ctx.state().db.store_photo(&job, &read).await.unwrap();
    }

    async fn groups(&self) -> Vec<Value> {
        let page = self.get("/api/faces/groups").await;
        let groups = page["groups"].as_array().unwrap().clone();
        assert_eq!(page["total"], groups.len());
        groups
    }

    /// The names of the people linked to a document, with where the link comes from.
    async fn people_in(&self, id: Uuid) -> Vec<(String, String)> {
        let links = self.get(&format!("/api/parties/documents/{id}")).await;
        let links = links["parties"].as_array().unwrap().iter();
        links
            .map(|l| (text(&l["party"]["name"]), text(&l["origin"])))
            .collect()
    }
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

/// Nothing a person would take for a page: a sky over a field. `n` makes it another picture.
fn scene(n: u8) -> RgbImage {
    RgbImage::from_fn(640, 480, |x, y| {
        let shade = ((x + y) / 16) as u8;
        Rgb(if y < 240 {
            [90, 140, 200u8.saturating_add(shade / 2)]
        } else {
            [40, 90 + shade, n]
        })
    })
}

/// Lines of dark strokes on white.
fn page() -> RgbImage {
    RgbImage::from_fn(800, 1100, |x, y| {
        let line = y % 30 < 14 && (60..740).contains(&x) && y > 60 && y < 1000;
        Rgb([if line && (x / 5) % 3 == 0 { 40 } else { 250 }; 3])
    })
}

fn jpeg(picture: &RgbImage) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    picture
        .write_to(&mut out, image::ImageFormat::Jpeg)
        .unwrap();
    out.into_inner()
}

/// A face of person `who`, a little different each time.
fn face(who: usize, variation: usize) -> Embedding {
    let mut numbers = [0f32; DIMENSIONS];
    numbers[who] = 1.0;
    numbers[64 + variation] = 0.4;
    Embedding::new(&numbers)
}

/// A face between two people: like `a` as the cosine of `likeness`.
fn like(a: usize, likeness: f32, rest: usize) -> Embedding {
    let mut numbers = [0f32; DIMENSIONS];
    numbers[a] = likeness;
    numbers[rest] = (1.0 - likeness * likeness).sqrt();
    Embedding::new(&numbers)
}

#[tokio::test]
async fn a_photo_shows_what_the_camera_wrote() {
    let library = Library::new().await;
    let id = library
        .add("IMG_0001.jpg", &samples::iphone_jpeg(&scene(1)))
        .await;
    let waiting = library.get(&format!("/api/photos/{id}")).await;
    assert_eq!(waiting["status"], "pending");
    library.read_all().await;

    let photo = library.get(&format!("/api/photos/{id}")).await;
    assert_eq!(photo["taken_at"], "2024-05-15T14:30:22");
    assert_eq!(photo["taken_from"], "exif");
    assert_eq!(photo["camera"], "Apple iPhone 15 Pro");
    assert_eq!(
        (&photo["width"], &photo["height"]),
        (&json!(640), &json!(480))
    );
    assert_eq!(photo["location_from"], "exif");
    assert_eq!(photo["country"], "VN");
    assert!(
        text(&photo["place"]).ends_with("Hà Nội"),
        "{}",
        photo["place"]
    );
    assert_eq!(
        (&photo["status"], &photo["is_photo"]),
        (&json!("done"), &json!(true))
    );

    for (size, width) in [("thumb", 512), ("large", 640)] {
        let uri = format!("/api/photos/{id}/image?size={size}");
        let (status, kind, data) = library.raw("GET", &uri, Value::Null).await;
        assert_eq!((status, kind.as_str()), (StatusCode::OK, "image/jpeg"));
        assert_eq!(
            image::load_from_memory(&data).unwrap().width(),
            width,
            "{size}"
        );
    }
}

#[tokio::test]
async fn the_name_then_the_file_date_a_photo_without_notes() {
    let library = Library::new().await;
    let named = library
        .add("IMG_20190203_101112.jpg", &jpeg(&scene(1)))
        .await;
    let bare = library.add("beach.jpg", &jpeg(&scene(2))).await;
    library.read_all().await;
    let photo = library.get(&format!("/api/photos/{named}")).await;
    assert_eq!(
        (text(&photo["taken_at"]), text(&photo["taken_from"])),
        ("2019-02-03T10:11:12".into(), "name".into())
    );
    let photo = library.get(&format!("/api/photos/{bare}")).await;
    assert_eq!(photo["taken_from"], "file");
}

#[tokio::test]
async fn papers_are_kept_out_of_the_library() {
    let library = Library::new().await;
    let scene_id = library.add("scene.jpg", &jpeg(&scene(1))).await;
    let page_id = library.add("page.jpg", &jpeg(&page())).await;
    let sign = library.add("sign.jpg", &jpeg(&scene(2))).await;
    library.read_all().await;
    let ids = |page: Value| -> Vec<String> {
        let photos = page["photos"].as_array().unwrap();
        photos.iter().map(|p| text(&p["id"])).collect()
    };
    let papers = ids(library.get("/api/photos?papers=true").await);
    assert_eq!(papers, [page_id.to_string()]);

    // Much text makes a paper of anything; a few words on a sign do not.
    library.set_text(scene_id, 12).await;
    assert_eq!(ids(library.get("/api/photos").await).len(), 2);
    library.set_text(scene_id, 80).await;
    assert_eq!(ids(library.get("/api/photos").await), [sign.to_string()]);

    // What the user says is final.
    let change = json!({ "ids": [page_id, scene_id], "is_photo": true });
    assert_eq!(library.ok("PATCH", "/api/photos", change).await, 2);
    library.set_text(scene_id, 90).await;
    assert_eq!(ids(library.get("/api/photos").await).len(), 3);
    let status = library.get("/api/photos/status").await;
    assert_eq!(
        (&status["photos"], &status["papers"], &status["waiting"]),
        (&json!(3), &json!(0), &json!(0))
    );
}

#[tokio::test]
async fn the_library_is_paged_by_date_and_filtered() {
    let library = Library::new().await;
    let mut ids = Vec::new();
    for (i, name) in [
        "20240105_1200 a.jpg",
        "20240120_1200 b.jpg",
        "20240301_1200 c.jpg",
        "20231231_1200 d.jpg",
    ]
    .iter()
    .enumerate()
    {
        ids.push(library.add(name, &jpeg(&scene(i as u8))).await.to_string());
    }
    library.read_all().await;
    let mut seen = Vec::new();
    let mut uri = "/api/photos?limit=3".to_string();
    loop {
        let page = library.get(&uri).await;
        seen.extend(
            page["photos"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| text(&p["id"])),
        );
        let Some(next) = page["next"].as_str() else {
            break;
        };
        uri = format!("/api/photos?limit=3&cursor={next}");
    }
    assert_eq!(seen, [&ids[2], &ids[1], &ids[0], &ids[3]].map(Clone::clone));

    let months = library.get("/api/photos/months").await;
    let months: Vec<_> = months
        .as_array()
        .unwrap()
        .iter()
        .map(|m| (m["year"].clone(), m["month"].clone(), m["count"].clone()))
        .collect();
    assert_eq!(
        months,
        [
            (json!(2024), json!(3), json!(1)),
            (json!(2024), json!(1), json!(2)),
            (json!(2023), json!(12), json!(1))
        ]
    );

    let count = |filter: &'static str| {
        let library = &library;
        async move {
            library.get(&format!("/api/photos?{filter}")).await["photos"]
                .as_array()
                .unwrap()
                .len()
        }
    };
    assert_eq!(count("from=2024-01-05&to=2024-01-20").await, 2);
    assert_eq!(count("located=true").await, 0);

    let change = json!({ "ids": [ids[0]], "favorite": true, "position": { "lat": 16.0678, "lon": 108.2208 } });
    library.ok("PATCH", "/api/photos", change).await;
    assert_eq!(count("favorite=true").await, 1);
    assert_eq!(count("bounds=108,15.9,108.4,16.2").await, 1);
    assert_eq!(count("bounds=105,20,106,21").await, 0);
    assert_eq!(
        count("query=da%20nang").await,
        1,
        "by place, without accents"
    );
    assert_eq!(count("query=nothing").await, 0);

    // Reading the file again keeps what the user set.
    library
        .ok(
            "PATCH",
            "/api/photos",
            json!({ "ids": [ids[1]], "taken_at": "1998-02-03T08:00:00" }),
        )
        .await;
    sqlx::query("UPDATE photos SET status = 'pending'")
        .execute(&library.ctx.state().db.pool)
        .await
        .unwrap();
    library.read_all().await;
    let photo = library.get(&format!("/api/photos/{}", ids[0])).await;
    assert_eq!(
        (&photo["lat"], &photo["favorite"], &photo["location_from"]),
        (&json!(16.0678), &json!(true), &json!("user"))
    );
    let photo = library.get(&format!("/api/photos/{}", ids[1])).await;
    assert_eq!(photo["taken_at"], "1998-02-03T08:00:00");
    // Until told to.
    library
        .ok("PATCH", "/api/photos", json!({ "ids": ids, "reset": true }))
        .await;
    library.read_all().await;
    let photo = library.get(&format!("/api/photos/{}", ids[1])).await;
    assert_eq!(photo["taken_at"], "2024-01-20T12:00:00");
    assert_eq!(count("located=true").await, 0);

    for (uri, body) in [
        ("/api/photos", json!({ "ids": [] })),
        (
            "/api/photos",
            json!({ "ids": [ids[0]], "position": { "lat": 91, "lon": 0 } }),
        ),
        (
            "/api/photos",
            json!({ "ids": [ids[0]], "taken_at": "0001-01-01T00:00:00" }),
        ),
    ] {
        assert_eq!(
            library.status_of("PATCH", uri, body).await,
            StatusCode::BAD_REQUEST
        );
    }
    // Albums are the groups documents are in; the favourite is on the cover.
    assert_eq!(library.get("/api/photos/albums").await, json!([]));
    let album = library
        .ok("POST", "/api/groups", json!({ "name": "Tết 2024" }))
        .await;
    let album = text(&album["id"]);
    library
        .ok("POST", "/api/groups", json!({ "name": "Empty" }))
        .await;
    let filed = json!({ "document_ids": [ids[0], ids[1]] });
    library
        .call("POST", &format!("/api/groups/{album}/documents"), filed)
        .await;
    let albums = library.get("/api/photos/albums").await;
    assert_eq!(
        albums,
        json!([{ "id": album, "name": "Tết 2024", "count": 2, "cover_id": ids[0] }])
    );
    let inside = library.get(&format!("/api/photos?album_id={album}")).await;
    assert_eq!(inside["photos"].as_array().unwrap().len(), 2);

    let none = json!({ "ids": [Uuid::new_v4()], "favorite": true });
    assert_eq!(
        library.status_of("PATCH", "/api/photos", none).await,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        library
            .status_of("GET", "/api/photos?bounds=1,2", Value::Null)
            .await,
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn a_broken_picture_fails_and_is_not_tried_forever() {
    let library = Library::new().await;
    let id = library
        .add("broken.jpg", b"\xFF\xD8\xFF\xE0 not a picture")
        .await;
    // The tries before the last; see below for the pauses between them.
    sqlx::query("UPDATE photos SET attempts = 3, updated_at = NOW() - INTERVAL '1 hour'")
        .execute(&library.ctx.state().db.pool)
        .await
        .unwrap();
    library.read_all().await;
    let photo = library.get(&format!("/api/photos/{id}")).await;
    assert_eq!(photo["status"], "failed");
    assert!(photo["error"].is_string());
    assert_eq!(library.get("/api/photos/status").await["failed"], 1);
    let uri = format!("/api/photos/{id}/image");
    assert_eq!(
        library.status_of("GET", &uri, Value::Null).await,
        StatusCode::NOT_FOUND
    );
    // A restart tries once more.
    assert_eq!(
        library.ctx.state().db.retry_failed_photos().await.unwrap(),
        1
    );
}

#[tokio::test]
async fn faces_of_one_person_become_one_group_and_a_record() {
    let library = Library::new().await;
    let both = library.photo_of(&[face(0, 0), face(1, 0)]).await;
    let first = library.photo_of(&[face(0, 1)]).await;
    library.photo_of(&[face(0, 2)]).await;
    let groups = library.groups().await;
    assert_eq!(groups.len(), 2);
    assert_eq!(
        (&groups[0]["photo_count"], &groups[1]["photo_count"]),
        (&json!(3), &json!(1))
    );

    // A name makes a record, and the photos are linked to it.
    let uri = format!("/api/faces/groups/{}", text(&groups[0]["id"]));
    let named = library
        .ok("PATCH", &uri, json!({ "name": "Nguyễn Thị Mai" }))
        .await;
    assert_eq!(named["person"]["name"], "Nguyễn Thị Mai");
    let link = ("Nguyễn Thị Mai".to_string(), "face".to_string());
    assert_eq!(library.people_in(first).await, [link.clone()]);
    // The next photo of her is hers by itself.
    let next = library.photo_of(&[face(0, 3)]).await;
    assert_eq!(library.people_in(next).await, [link]);
    let party = text(&named["person"]["id"]);
    let hers = library.get(&format!("/api/photos?party_id={party}")).await;
    assert_eq!(hers["photos"].as_array().unwrap().len(), 4);
    let photo = library.get(&format!("/api/photos/{both}")).await;
    assert_eq!(photo["faces"][0]["person"]["id"], party.as_str());
    assert_eq!(photo["faces"][1]["person"], Value::Null);
    let documents = library
        .get(&format!("/api/parties/{party}/documents"))
        .await;
    assert_eq!(documents["total"], 4);

    // The same name again is the same person: the groups become one, though they share a photo.
    let other = text(&groups[1]["id"]);
    library
        .ok(
            "PATCH",
            &format!("/api/faces/groups/{other}"),
            json!({ "party_id": party }),
        )
        .await;
    assert_eq!(library.groups().await.len(), 1);

    // Taking the name back takes the links with it.
    let id = text(&library.groups().await[0]["id"]);
    library
        .ok(
            "PATCH",
            &format!("/api/faces/groups/{id}"),
            json!({ "remove_name": true }),
        )
        .await;
    assert!(library.people_in(first).await.is_empty());
}

#[tokio::test]
async fn the_user_corrects_who_is_who() {
    let library = Library::new().await;
    let kept = library.photo_of(&[face(0, 0)]).await;
    let wrong = library.photo_of(&[face(0, 1)]).await;
    library.photo_of(&[face(0, 2)]).await;
    let group = text(&library.groups().await[0]["id"]);
    library
        .ok(
            "PATCH",
            &format!("/api/faces/groups/{group}"),
            json!({ "name": "Lan" }),
        )
        .await;

    // Not her, but her sister.
    let faces = library
        .get(&format!("/api/faces/groups/{group}/faces"))
        .await;
    let faces = faces.as_array().unwrap();
    let moved = faces
        .iter()
        .find(|f| f["photo_id"] == json!(wrong))
        .unwrap();
    let body = json!({ "face_ids": [moved["id"]], "name": "Liên" });
    assert_eq!(library.ok("POST", "/api/faces/move", body).await, 1);
    let of = |name: &str| vec![(name.to_string(), "face".to_string())];
    assert_eq!(library.people_in(kept).await, of("Lan"));
    assert_eq!(library.people_in(wrong).await, of("Liên"));
    assert_eq!(library.groups().await.len(), 2);

    // Nobody in particular.
    let body = json!({ "face_ids": [moved["id"]] });
    library.ok("POST", "/api/faces/move", body).await;
    assert!(library.people_in(wrong).await.is_empty());
    let groups = library.groups().await;
    assert_eq!(groups.len(), 2, "{groups:?}");

    // One she was unlinked from by hand stays so.
    let party = text(&groups[0]["person"]["id"]);
    library
        .ok(
            "DELETE",
            &format!("/api/parties/documents/{kept}/{party}"),
            Value::Null,
        )
        .await;
    library.find_faces(kept, &[face(0, 0)]).await;
    assert!(library.people_in(kept).await.is_empty());

    let body = json!({ "face_ids": [Uuid::new_v4()], "name": "Nobody" });
    assert_eq!(
        library.status_of("POST", "/api/faces/move", body).await,
        StatusCode::NOT_FOUND
    );
    let organisation = library
        .ok(
            "POST",
            "/api/parties",
            json!({ "kind": "organization", "name": "ACB" }),
        )
        .await;
    let body = json!({ "party_id": organisation["id"] });
    let uri = format!("/api/faces/groups/{group}");
    assert_eq!(
        library.status_of("PATCH", &uri, body).await,
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn uncertain_likeness_is_asked_about_once() {
    let library = Library::new().await;
    library.photo_of(&[like(0, 1.0, 9)]).await;
    library.photo_of(&[like(0, 0.46, 10)]).await;
    library.photo_of(&[like(0, 0.30, 11)]).await;
    assert_eq!(library.groups().await.len(), 3);
    let questions = library.get("/api/faces/questions").await;
    assert_eq!(questions.as_array().unwrap().len(), 1, "{questions}");
    let (a, b) = (
        text(&questions[0]["first"]["id"]),
        text(&questions[0]["second"]["id"]),
    );
    library
        .ok(
            "POST",
            &format!("/api/faces/groups/{a}/distinct"),
            json!({ "other_id": b }),
        )
        .await;
    assert_eq!(library.get("/api/faces/questions").await, json!([]));
    // Someone may say otherwise later.
    let merged = library
        .ok(
            "POST",
            &format!("/api/faces/groups/{a}/merge"),
            json!({ "other_id": b }),
        )
        .await;
    assert_eq!(merged["photo_count"], 2);
    let itself = json!({ "other_id": a });
    assert_eq!(
        library
            .status_of("POST", &format!("/api/faces/groups/{a}/merge"), itself)
            .await,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn two_faces_in_one_photo_are_two_people() {
    let library = Library::new().await;
    library.photo_of(&[face(0, 0), face(0, 1)]).await;
    assert_eq!(library.groups().await.len(), 2);
    assert_eq!(library.get("/api/faces/questions").await, json!([]));
}

#[tokio::test]
async fn faces_can_be_hidden_turned_off_and_forgotten() {
    let library = Library::new().await;
    let id = library.photo_of(&[face(0, 0)]).await;
    let group = text(&library.groups().await[0]["id"]);
    let uri = format!("/api/faces/groups/{group}");
    library.ok("PATCH", &uri, json!({ "hidden": true })).await;
    assert!(library.groups().await.is_empty());
    assert_eq!(
        library.get("/api/faces/groups?hidden=true").await["total"],
        1
    );
    library
        .ok("PATCH", &uri, json!({ "hidden": false, "name": "Mai" }))
        .await;

    // A face can be shown by itself.
    let shown = library.get(&format!("/api/photos/{id}")).await["faces"][0]["id"].clone();
    let uri = format!("/api/faces/{}/image", text(&shown));
    let (status, kind, _) = library.raw("GET", &uri, Value::Null).await;
    assert_eq!((status, kind.as_str()), (StatusCode::OK, "image/jpeg"));

    assert_eq!(library.ok("DELETE", "/api/faces", Value::Null).await, 1);
    assert!(library.groups().await.is_empty());
    assert!(
        library.people_in(id).await.is_empty(),
        "the link came from the face"
    );
    let status = library.get("/api/photos/status").await;
    assert_eq!(
        (&status["faces"], &status["faces_enabled"]),
        (&json!(0), &json!(false))
    );
    let db = &library.ctx.state().db;
    db.claim_photos(10, true).await.unwrap();
    assert!(
        db.claim_photos(10, true).await.unwrap().is_empty(),
        "turned off"
    );
    let status = library
        .ok("PUT", "/api/faces/settings", json!({ "enabled": true }))
        .await;
    assert_eq!(status["faces_enabled"], true);

    // The record of the person is the user's, and stays.
    let people = library.get("/api/parties?kind=person").await;
    assert_eq!(people["total"], 1);
}

#[tokio::test]
async fn a_photo_that_turns_out_to_be_a_paper_has_no_faces() {
    let library = Library::new().await;
    let id = library.photo_of(&[face(0, 0)]).await;
    library.set_text(id, 60).await;
    assert!(library.groups().await.is_empty());
    let photo = library.get(&format!("/api/photos/{id}")).await;
    assert_eq!(
        (&photo["is_photo"], &photo["faces_read"]),
        (&json!(false), &json!(false))
    );
}

#[tokio::test]
async fn photos_belong_to_their_owner() {
    let library = Library::new().await;
    let id = library.photo_of(&[face(0, 0)]).await;
    let photo = library.get(&format!("/api/photos/{id}")).await;
    let face_id = text(&photo["faces"][0]["id"]);
    let group = text(&photo["faces"][0]["group_id"]);

    let auth = library.ctx.auth_helper();
    let other = auth.create_test_user().await;
    let token = auth.login_user(&other.username, &other.password).await;
    let other = Library {
        user: other.user_response.id,
        token,
        files: tempfile::tempdir().unwrap(),
        ctx: library.ctx,
    };
    for uri in [
        format!("/api/photos/{id}"),
        format!("/api/photos/{id}/image"),
        format!("/api/faces/{face_id}/image"),
        format!("/api/faces/groups/{group}/faces"),
    ] {
        assert_eq!(
            other.status_of("GET", &uri, Value::Null).await,
            StatusCode::NOT_FOUND,
            "{uri}"
        );
    }
    assert_eq!(other.get("/api/photos").await["photos"], json!([]));
    assert!(other.groups().await.is_empty());
    let change = json!({ "ids": [id], "favorite": true });
    assert_eq!(
        other.status_of("PATCH", "/api/photos", change).await,
        StatusCode::NOT_FOUND
    );
    let own = other.photo_of(&[face(0, 1)]).await;
    let own = other.get(&format!("/api/photos/{own}")).await["faces"][0].clone();
    assert_ne!(
        own["group_id"],
        group.as_str(),
        "nobody is recognised by another's photos"
    );
    for (uri, body) in [
        (
            format!("/api/faces/groups/{}/merge", text(&own["group_id"])),
            json!({ "other_id": group }),
        ),
        (
            "/api/faces/move".to_string(),
            json!({ "face_ids": [own["id"]], "group_id": group }),
        ),
        (
            "/api/faces/move".to_string(),
            json!({ "face_ids": [face_id] }),
        ),
    ] {
        assert_eq!(
            other.status_of("POST", &uri, body).await,
            StatusCode::NOT_FOUND,
            "{uri}"
        );
    }
}

/// The people list, hidden or not, as (name, photos).
async fn people(library: &Library, hidden: bool) -> Vec<(String, i64)> {
    let page = library
        .get(&format!("/api/faces/groups?hidden={hidden}"))
        .await;
    let groups = page["groups"].as_array().unwrap().iter();
    groups
        .map(|g| {
            (
                text(&g["person"]["name"]),
                g["photo_count"].as_i64().unwrap(),
            )
        })
        .collect()
}

#[tokio::test]
async fn records_joined_or_taken_apart_take_their_photos_along() {
    let library = Library::new().await;
    let named = |name: &'static str, who: usize| {
        let library = &library;
        async move {
            let photo = library.photo_of(&[face(who, 0)]).await;
            let shown = library.get(&format!("/api/photos/{photo}")).await;
            let group = text(&shown["faces"][0]["group_id"]);
            let uri = format!("/api/faces/groups/{group}");
            let group = library.ok("PATCH", &uri, json!({ "name": name })).await;
            (photo, text(&group["id"]), text(&group["person"]["id"]))
        }
    };
    let (_, group, mai) = named("Mai", 0).await;
    let (_, _, lan) = named("Lan", 1).await;
    let body = json!({ "party_id": lan });
    library
        .ok("POST", &format!("/api/parties/{mai}/merge"), body)
        .await;
    assert_eq!(people(&library, false).await, [("Mai".to_string(), 2)]);

    // Hiding, and showing again, is for the whole person.
    let uri = format!("/api/faces/groups/{group}");
    library.ok("PATCH", &uri, json!({ "hidden": true })).await;
    assert!(people(&library, false).await.is_empty());
    assert_eq!(people(&library, true).await, [("Mai".to_string(), 2)]);
    library.ok("PATCH", &uri, json!({ "hidden": false })).await;

    // A photo of Lan's face, taken while the two were one, is Lan's when they are two again.
    let later = library.photo_of(&[face(1, 1)]).await;
    assert_eq!(library.people_in(later).await[0].0, "Mai");
    library
        .ok("POST", &format!("/api/parties/{lan}/separate"), Value::Null)
        .await;
    assert_eq!(library.people_in(later).await[0].0, "Lan");
    assert_eq!(
        people(&library, false).await,
        [("Lan".to_string(), 2), ("Mai".to_string(), 1)]
    );

    // Someone taken out of a photo stays out after the records are joined.
    let uri = format!("/api/parties/documents/{later}/{lan}");
    library.ok("DELETE", &uri, Value::Null).await;
    let body = json!({ "party_id": lan });
    library
        .ok("POST", &format!("/api/parties/{mai}/merge"), body)
        .await;
    let uri = format!("/api/faces/groups/{group}");
    let group = library.ok("PATCH", &uri, json!({ "party_id": mai })).await;
    assert!(library.people_in(later).await.is_empty());

    // Without a name they are one person nobody knows.
    let uri = format!("/api/faces/groups/{}", text(&group["id"]));
    library
        .ok("PATCH", &uri, json!({ "remove_name": true }))
        .await;
    let groups = library.groups().await;
    assert_eq!((groups.len(), &groups[0]["photo_count"]), (1, &json!(3)));
}

#[tokio::test]
async fn someone_hidden_stays_hidden_when_more_faces_join() {
    let library = Library::new().await;
    library.photo_of(&[like(0, 1.0, 9)]).await;
    let hidden = text(&library.groups().await[0]["id"]);
    let uri = format!("/api/faces/groups/{hidden}");
    library.ok("PATCH", &uri, json!({ "hidden": true })).await;
    // Too different at first, so somebody new; the next one lies between the two.
    library.photo_of(&[like(0, 0.45, 9)]).await;
    assert_eq!(library.groups().await.len(), 1);
    library.photo_of(&[like(0, 0.85, 9)]).await;
    library.photo_of(&[like(0, 0.8, 9)]).await;
    assert!(
        library.groups().await.is_empty(),
        "joined, and still hidden"
    );
}

#[tokio::test]
async fn faces_deleted_while_a_photo_is_read_do_not_come_back() {
    let library = Library::new().await;
    let id = library.add("a.jpg", &jpeg(&scene(1))).await;
    library.ok("DELETE", "/api/faces", Value::Null).await;
    library.find_faces(id, &[face(0, 0)]).await;
    let status = library.get("/api/photos/status").await;
    assert_eq!(
        (&status["faces"], &status["waiting"]),
        (&json!(0), &json!(0))
    );

    // A worker that was thought gone does not undo what the user did meanwhile.
    let body = json!({ "enabled": true });
    library.ok("PUT", "/api/faces/settings", body).await;
    let id = library.photo_of(&[face(0, 0)]).await;
    let shown = library.get(&format!("/api/photos/{id}")).await;
    let body = json!({ "face_ids": [shown["faces"][0]["id"]], "name": "Mai" });
    library.ok("POST", "/api/faces/move", body).await;
    library.find_faces(id, &[face(0, 0), face(1, 0)]).await;
    let shown = library.get(&format!("/api/photos/{id}")).await;
    assert_eq!(shown["faces"].as_array().unwrap().len(), 1);
    assert_eq!(shown["faces"][0]["person"]["name"], "Mai");
}

#[tokio::test]
async fn a_picture_that_cannot_be_read_waits_longer_each_time() {
    let library = Library::new().await;
    let id = library.add("a.jpg", b"\xff\xd8\xff\xe0 no picture").await;
    let db = &library.ctx.state().db;
    let earlier = |minutes: i32| async move {
        sqlx::query("UPDATE photos SET updated_at = updated_at - make_interval(mins => $1)")
            .bind(minutes)
            .execute(&db.pool)
            .await
            .unwrap();
    };
    for (attempt, wait) in [(1, 1), (2, 4), (3, 9)] {
        let job = db.claim_photos(5, false).await.unwrap().remove(0);
        assert_eq!((job.document_id, job.attempts), (id, attempt));
        db.fail_photo(&job, "unreachable").await.unwrap();
        earlier(wait - 1).await;
        assert!(db.claim_photos(5, false).await.unwrap().is_empty());
        earlier(1).await;
    }
    let job = db.claim_photos(5, false).await.unwrap().remove(0);
    db.fail_photo(&job, "unreachable").await.unwrap();
    assert_eq!(library.get("/api/photos/status").await["failed"], 1);
    assert_eq!(db.retry_failed_photos().await.unwrap(), 1);

    // One that ends the server every time is given up for good.
    for _ in 0..4 {
        assert_eq!(db.claim_photos(5, false).await.unwrap().len(), 1);
        earlier(20).await;
    }
    assert!(db.claim_photos(5, false).await.unwrap().is_empty());
    let photo = library.get(&format!("/api/photos/{id}")).await;
    assert_eq!(photo["status"], "failed");
    assert_eq!(db.retry_failed_photos().await.unwrap(), 0);
}

#[tokio::test]
async fn a_time_still_to_be_read_is_not_shifted() {
    let library = Library::new().await;
    let id = library.add("20240105_1200 a.jpg", &jpeg(&scene(1))).await;
    let shift = json!({ "ids": [id], "shift_minutes": 60 });
    let status = library
        .status_of("PATCH", "/api/photos", shift.clone())
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    library.read_all().await;
    library.ok("PATCH", "/api/photos", shift).await;
    let photo = library.get(&format!("/api/photos/{id}")).await;
    assert_eq!(photo["taken_at"], "2024-01-05T13:00:00");

    let body = json!({ "ids": [id], "shift_minutes": i32::MIN });
    let status = library.status_of("PATCH", "/api/photos", body).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Whoever says that it is a photo wants the people in it, whatever it looks like.
    let body = json!({ "ids": [id], "is_photo": true });
    library.ok("PATCH", "/api/photos", body).await;
    let jobs = library.ctx.state().db.claim_photos(5, true).await.unwrap();
    assert!(jobs[0].said_photo && jobs[0].wants_faces);
}
