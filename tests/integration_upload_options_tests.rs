//! What a client may say about an upload, what it is told beforehand, and what becomes of the files
//! when their owner goes.

use axum::{body::Body, http::Request, http::StatusCode};
use serde_json::{json, Value};
use tower::ServiceExt;
use uuid::Uuid;

use readur::test_utils::{TestConfigBuilder, TestContext};

const BOUNDARY: &str = "readur-upload-options-boundary";

struct Session {
    ctx: TestContext,
    user: Uuid,
    token: String,
    files: tempfile::TempDir,
}

impl Session {
    async fn new() -> Self {
        let files = tempfile::tempdir().unwrap();
        let config = TestConfigBuilder::default().with_upload_path(files.path().to_str().unwrap());
        let ctx = TestContext::with_config(config).await;
        let auth = ctx.auth_helper();
        let user = auth.create_test_user().await;
        let token = auth.login_user(&user.username, &user.password).await;
        Self {
            user: user.user_response.id,
            ctx,
            token,
            files,
        }
    }

    async fn send(&self, request: Request<Body>) -> (StatusCode, Value) {
        let response = self.ctx.app().clone().oneshot(request).await.unwrap();
        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX);
        let body = serde_json::from_slice(&body.await.unwrap()).unwrap_or(Value::Null);
        (status, body)
    }

    async fn call(&self, method: &str, uri: &str, body: Value) -> (StatusCode, Value) {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header("Authorization", format!("Bearer {}", self.token))
            .header("Content-Type", "application/json");
        self.send(request.body(Body::from(body.to_string())).unwrap())
            .await
    }

    async fn upload(&self, fields: &[(&str, &str)], text: &str) -> (StatusCode, Value) {
        let mut body = String::new();
        for (name, value) in fields {
            body.push_str(&format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            ));
        }
        body.push_str(&format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.txt\"\r\n\
             Content-Type: text/plain\r\n\r\n{text}\r\n--{BOUNDARY}--\r\n"
        ));
        let kind = format!("multipart/form-data; boundary={BOUNDARY}");
        let request = Request::builder()
            .method("POST")
            .uri("/api/documents")
            .header("Authorization", format!("Bearer {}", self.token))
            .header("Content-Type", kind);
        self.send(request.body(Body::from(body)).unwrap()).await
    }

    async fn languages_of(&self, document: &Value) -> Option<Vec<String>> {
        sqlx::query_scalar("SELECT ocr_languages FROM documents WHERE id = $1::uuid")
            .bind(document["id"].as_str().unwrap())
            .fetch_one(&self.ctx.state().db.pool)
            .await
            .unwrap()
    }
}

#[tokio::test]
async fn languages_of_an_upload_are_for_that_document_only() {
    let me = Session::new().await;
    let (_, before) = me.call("GET", "/api/settings", Value::Null).await;
    let (status, document) = me.upload(&[("ocr_languages", "eng")], "one").await;
    assert_eq!(status, StatusCode::OK, "{document}");
    assert_eq!(me.languages_of(&document).await, Some(vec!["eng".into()]));
    let (_, plain) = me.upload(&[], "two").await;
    assert_eq!(me.languages_of(&plain).await, None);

    let uri = format!("/api/documents/{}/ocr/retry", plain["id"].as_str().unwrap());
    let (status, answer) = me.call("POST", &uri, json!({ "languages": ["eng"] })).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(me.languages_of(&plain).await, Some(vec!["eng".into()]));
    let (status, _) = me.call("POST", &uri, json!({ "languages": ["xxx"] })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (_, after) = me.call("GET", "/api/settings", Value::Null).await;
    assert_eq!(before, after);
}

#[tokio::test]
async fn the_date_of_a_file_comes_with_it() {
    let me = Session::new().await;
    let modified = |document: &Value| {
        let id: Uuid = document["id"].as_str().unwrap().parse().unwrap();
        let pool = me.ctx.state().db.pool.clone();
        async move {
            sqlx::query_scalar::<_, Option<chrono::DateTime<chrono::Utc>>>(
                "SELECT original_modified_at FROM documents WHERE id = $1",
            )
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    let day = "2019-02-03T10:11:12Z";
    let (_, document) = me.upload(&[("original_modified_at", day)], "one").await;
    assert_eq!(modified(&document).await, Some(day.parse().unwrap()));
    // A clock that runs ahead says nothing.
    let ahead = "2999-01-01T00:00:00Z";
    let (_, document) = me.upload(&[("original_modified_at", ahead)], "two").await;
    assert!(modified(&document).await.unwrap() <= chrono::Utc::now());
    let (status, _) = me
        .upload(&[("original_modified_at", "yesterday")], "three")
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_client_learns_what_it_may_send() {
    let me = Session::new().await;
    let server = &me.ctx.state().config;
    let (status, options) = me
        .call("GET", "/api/documents/upload/options", Value::Null)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(options["max_file_size_mb"], server.max_file_size_mb);
    let extensions = options["extensions"].as_array().unwrap();
    for extension in ["pdf", "xlsx", "md", "heic", "rtf"] {
        assert!(extensions.contains(&json!(extension)), "{options}");
    }
    assert!(!extensions.contains(&json!("mp4")));
    me.call("PUT", "/api/settings", json!({ "max_file_size_mb": 3 }))
        .await;
    let (_, options) = me
        .call("GET", "/api/documents/upload/options", Value::Null)
        .await;
    assert_eq!(options["max_file_size_mb"], 3);
}

#[tokio::test]
async fn a_deleted_user_leaves_no_files() {
    let me = Session::new().await;
    for text in ["one", "two", "three"] {
        let (status, _) = me.upload(&[], text).await;
        assert_eq!(status, StatusCode::OK);
    }
    let stored = || {
        walkdir::WalkDir::new(me.files.path())
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().is_some_and(|e| e == "txt"))
            .count()
    };
    assert_eq!(stored(), 3);
    assert!(readur::services::users::delete(me.ctx.state(), me.user)
        .await
        .unwrap());
    assert_eq!(stored(), 0);
    let again = readur::services::users::delete(me.ctx.state(), me.user);
    assert!(!again.await.unwrap());
}
