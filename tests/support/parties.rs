//! A user with records of people and organisations, and a model that answers as a test says.

// Each suite uses some of it.
#![allow(dead_code)]

use axum::http::StatusCode;
use serde_json::{json, Value};
use tower::util::ServiceExt;
use uuid::Uuid;
use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use readur::knowledge::worker;
use readur::test_utils::{document_helpers, TestContext};

pub struct Session<'a> {
    pub ctx: &'a TestContext,
    pub user: Uuid,
    pub token: String,
}

impl<'a> Session<'a> {
    pub async fn new(ctx: &'a TestContext) -> Self {
        let auth = ctx.auth_helper();
        let admin = auth.create_admin_user().await;
        let token = auth.login_user(&admin.username, &admin.password).await;
        Self {
            ctx,
            user: admin.user_response.id,
            token,
        }
    }

    pub async fn raw(&self, method: &str, uri: &str, body: String) -> (StatusCode, String) {
        let request = axum::http::Request::builder()
            .method(method)
            .uri(uri)
            .header("authorization", format!("Bearer {}", self.token))
            .header("content-type", "application/json")
            .body(axum::body::Body::from(body))
            .unwrap();
        let response = self.ctx.app().clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, String::from_utf8(bytes.to_vec()).unwrap())
    }

    pub async fn call(&self, method: &str, uri: &str, body: Value) -> (StatusCode, Value) {
        let (status, text) = self.raw(method, uri, body.to_string()).await;
        (status, serde_json::from_str(&text).unwrap_or(Value::Null))
    }

    /// The answer of a request that must succeed.
    pub async fn ok(&self, method: &str, uri: &str, body: Value) -> Value {
        let (status, answer) = self.call(method, uri, body).await;
        assert!(status.is_success(), "{method} {uri}: {status} {answer}");
        answer
    }

    pub async fn get(&self, uri: &str) -> Value {
        self.ok("GET", uri, Value::Null).await
    }

    pub async fn party(&self, kind: &str, name: &str, facts: Value) -> String {
        let body = json!({ "kind": kind, "name": name, "facts": facts });
        id(&self.ok("POST", "/api/parties", body).await)
    }

    pub async fn document(&self, name: &str, text: &str) -> Uuid {
        let mut doc = document_helpers::create_test_document(self.user);
        doc.file_hash = Some(Uuid::new_v4().simple().to_string());
        doc.original_filename = name.into();
        doc.ocr_text = Some(text.into());
        self.ctx.state().db.create_document(doc).await.unwrap().id
    }

    /// Makes `server` the model, then analyses `document`.
    pub async fn analyse(&self, server: &MockServer, document: Uuid) {
        let body = json!({ "name": format!("Test {}", Uuid::new_v4()), "kind": "openai_compatible",
                           "model": "small", "is_active": true, "base_url": format!("{}/v1", server.uri()) });
        self.ok("POST", "/api/knowledge/providers", body).await;
        self.again(document).await;
    }

    pub async fn again(&self, document: Uuid) {
        let db = &self.ctx.state().db;
        db.enqueue_analysis_after_ocr(document).await.unwrap();
        assert_eq!(
            worker::drain_once(db).await.unwrap(),
            worker::Drained::Tried(1)
        );
    }

    /// `(name, roles, reason)` of the document's parties.
    pub async fn parties_of(&self, document: Uuid) -> Vec<(String, Value, Value)> {
        let found = self
            .get(&format!("/api/parties/documents/{document}"))
            .await;
        let parties = found["parties"].as_array().unwrap().iter();
        parties
            .map(|p| {
                let name = p["party"]["name"].as_str().unwrap().to_string();
                (name, p["roles"].clone(), p["reason"].clone())
            })
            .collect()
    }
}

pub fn id(record: &Value) -> String {
    record["id"].as_str().expect("a record").to_string()
}

pub fn fact<'v>(record: &'v Value, field: &str) -> &'v Value {
    let facts = record["facts"].as_array().unwrap();
    facts
        .iter()
        .find(|f| f["field"] == field)
        .unwrap_or_else(|| panic!("no {field} in {record}"))
}

/// A model that answers `entities` to the first question about a text holding `marker`, and
/// `facts` to the second.
pub async fn model(server: &MockServer, marker: &'static str, entities: Value, facts: Value) {
    let reply = |answer: Value| {
        ResponseTemplate::new(200)
            .set_body_json(json!({ "choices": [{ "message": { "content": answer.to_string() } }] }))
    };
    let first = json!({ "title": "Giấy tờ", "summary": "Tóm tắt.", "entities": entities });
    for (question, answer) in [
        ("You file documents", first),
        ("You read one document", json!({ "facts": facts })),
    ] {
        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .and(body_string_contains(marker))
            .and(body_string_contains(question))
            .respond_with(reply(answer))
            .mount(server)
            .await;
    }
}
