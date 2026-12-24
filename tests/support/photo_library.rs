//! A user with a photo library: adding pictures, and faces found in them without face models.

// Each suite uses some of it.
#![allow(dead_code)]

use axum::http::StatusCode;
use image::{Rgb, RgbImage};
use serde_json::{json, Value};
use tower::util::ServiceExt;
use uuid::Uuid;

use readur::db::photos::{PhotoJob, PhotoRead};
use readur::ingestion::document_ingestion::{
    DeduplicationPolicy, DocumentIngestionRequest, DocumentIngestionService, IngestionResult,
};
use readur::photos::faces::{groups::DIMENSIONS, Embedding, Face};
use readur::photos::worker::Worker;
use readur::test_utils::{TestConfigBuilder, TestContext};

pub struct Library {
    pub ctx: TestContext,
    pub user: Uuid,
    pub token: String,
    pub files: tempfile::TempDir,
}

impl Library {
    pub async fn new() -> Self {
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

    pub async fn raw(&self, method: &str, uri: &str, body: Value) -> (StatusCode, String, Vec<u8>) {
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

    pub async fn call(&self, method: &str, uri: &str, body: Value) -> (StatusCode, Value) {
        let (status, _, body) = self.raw(method, uri, body).await;
        (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
    }

    pub async fn ok(&self, method: &str, uri: &str, body: Value) -> Value {
        let (status, answer) = self.call(method, uri, body).await;
        assert!(status.is_success(), "{method} {uri}: {status} {answer}");
        answer
    }

    pub async fn get(&self, uri: &str) -> Value {
        self.ok("GET", uri, Value::Null).await
    }

    pub async fn status_of(&self, method: &str, uri: &str, body: Value) -> StatusCode {
        self.call(method, uri, body).await.0
    }

    pub async fn add(&self, name: &str, data: &[u8]) -> Uuid {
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
    pub async fn read_all(&self) {
        let state = self.ctx.state();
        let worker = Worker::new(
            state.db.clone(),
            (*state.file_service).clone(),
            self.files.path().join("no-models"),
        );
        while worker.drain_once().await.unwrap() > 0 {}
    }

    /// Stores the text OCR found.
    pub async fn set_text(&self, id: Uuid, words: usize) {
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
    pub async fn photo_of(&self, faces: &[Embedding]) -> Uuid {
        let own = Uuid::new_v4();
        let mut picture = jpeg(&scene(own.as_bytes()[0]));
        // One byte makes too few pictures: two alike are one document. A decoder stops before this.
        picture.extend_from_slice(own.as_bytes());
        let id = self.add(&format!("{own}.jpg"), &picture).await;
        self.find_faces(id, faces).await;
        id
    }

    pub async fn find_faces(&self, id: Uuid, faces: &[Embedding]) {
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

    pub async fn groups(&self) -> Vec<Value> {
        let page = self.get("/api/faces/groups").await;
        let groups = page["groups"].as_array().unwrap().clone();
        assert_eq!(page["total"], groups.len());
        groups
    }

    /// The names of the people linked to a document, with where the link comes from.
    pub async fn people_in(&self, id: Uuid) -> Vec<(String, String)> {
        let links = self.get(&format!("/api/parties/documents/{id}")).await;
        let links = links["parties"].as_array().unwrap().iter();
        links
            .map(|l| (text(&l["party"]["name"]), text(&l["origin"])))
            .collect()
    }
}

pub fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

/// Nothing a person would take for a page: a sky over a field. `n` makes it another picture.
pub fn scene(n: u8) -> RgbImage {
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
pub fn page() -> RgbImage {
    RgbImage::from_fn(800, 1100, |x, y| {
        let line = y % 30 < 14 && (60..740).contains(&x) && y > 60 && y < 1000;
        Rgb([if line && (x / 5) % 3 == 0 { 40 } else { 250 }; 3])
    })
}

pub fn jpeg(picture: &RgbImage) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    picture
        .write_to(&mut out, image::ImageFormat::Jpeg)
        .unwrap();
    out.into_inner()
}

/// A face of person `who`, a little different each time.
pub fn face(who: usize, variation: usize) -> Embedding {
    let mut numbers = [0f32; DIMENSIONS];
    numbers[who] = 1.0;
    numbers[64 + variation] = 0.4;
    Embedding::new(&numbers)
}

/// A face between two people: like `a` as the cosine of `likeness`.
pub fn like(a: usize, likeness: f32, rest: usize) -> Embedding {
    let mut numbers = [0f32; DIMENSIONS];
    numbers[a] = likeness;
    numbers[rest] = (1.0 - likeness * likeness).sqrt();
    Embedding::new(&numbers)
}
