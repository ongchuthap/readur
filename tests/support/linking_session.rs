//! An administrator's session on a test server, with documents that are read for names.
// Not every test file uses all of it.
#![allow(dead_code)]

use axum::http::StatusCode;
use serde_json::{json, Value};
use tower::util::ServiceExt;
use uuid::Uuid;

use readur::services::linking::worker;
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

    pub async fn call(&self, method: &str, uri: &str, body: Value) -> (StatusCode, Value) {
        let request = axum::http::Request::builder()
            .method(method)
            .uri(uri)
            .header("authorization", format!("Bearer {}", self.token))
            .header("content-type", "application/json")
            .body(axum::body::Body::from(body.to_string()))
            .unwrap();
        let response = self.ctx.app().clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let text = String::from_utf8(bytes.to_vec()).unwrap();
        (status, serde_json::from_str(&text).unwrap_or(json!(text)))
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
        let made = self.ok("POST", "/api/parties", body).await;
        made["id"].as_str().unwrap().to_string()
    }

    /// Puts a document in the archive whose text is still to be read.
    pub async fn arrives(&self, name: &str, text: &str) -> Uuid {
        let mut doc = document_helpers::create_test_document(self.user);
        doc.file_hash = Some(Uuid::new_v4().simple().to_string());
        doc.original_filename = name.into();
        doc.content = None;
        doc.ocr_text = Some(text.into());
        self.ctx.state().db.create_document(doc).await.unwrap().id
    }

    pub async fn document(&self, name: &str, text: &str) -> Uuid {
        let id = self.arrives(name, text).await;
        let db = &self.ctx.state().db;
        db.read_document_names(id, None).await.unwrap();
        id
    }

    /// Lets the background catch up.
    pub async fn settle_down(&self) {
        while worker::look(&self.ctx.state().db).await.unwrap().is_some() {}
    }

    pub async fn around(&self, id: &str, query: &str) -> Value {
        self.get(&format!("/api/parties/{id}/around?{query}")).await
    }

    /// The names found in a document: `(name, record, decided by)`.
    pub async fn names_in(&self, document: Uuid) -> Vec<(String, Value, Value)> {
        let found = self
            .get(&format!("/api/parties/documents/{document}/names"))
            .await;
        let names = found["names"].as_array().unwrap().iter();
        names
            .map(|n| {
                let name = n["name"].as_str().unwrap().to_string();
                (name, n["party"]["id"].clone(), n["settled_by"].clone())
            })
            .collect()
    }

    pub async fn total(&self) -> i64 {
        self.get("/api/parties").await["total"].as_i64().unwrap()
    }

    pub async fn settle(&self, kind: &str, name: &str, action: &str, party: Option<&str>) -> Value {
        let body = json!({ "kind": kind, "name": name, "action": action, "party_id": party });
        self.ok("POST", "/api/parties/mentions", body).await
    }
}

/// The names of a list of neighbours, or of names in a text.
pub fn names(list: &Value) -> Vec<&str> {
    let list = list.as_array().expect("a list").iter();
    list.map(|n| {
        let named = if n["party"]["name"].is_string() {
            &n["party"]
        } else {
            n
        };
        named["name"].as_str().expect("a name")
    })
    .collect()
}
