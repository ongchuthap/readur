//! Rules: what is done by itself to documents that match a filter, once for each.

use axum::http::StatusCode;
use chrono::{Duration, Utc};
use readur::services::{linking::worker as reader, rules::worker as rules};
use serde_json::{json, Value};
use uuid::Uuid;

#[path = "support/photo_library.rs"]
mod photo_library;
use photo_library::*;

/// A document whose text was read and looked through.
async fn paper(library: &Library, file: &str, words: &str) -> Uuid {
    let id = library.add(file, file.as_bytes()).await;
    set_words(library, id, words).await;
    id
}

async fn set_words(library: &Library, id: Uuid, words: &str) {
    let db = &library.ctx.state().db;
    sqlx::query("UPDATE documents SET ocr_text = $2, ocr_status = 'completed' WHERE id = $1")
        .bind(id)
        .bind(words)
        .execute(&db.pool)
        .await
        .unwrap();
    while reader::look(db).await.unwrap().is_some() {}
}

async fn details(library: &Library, id: Uuid, details: Value) {
    let uri = format!("/api/knowledge/documents/{id}");
    library.ok("PATCH", &uri, details).await;
}

async fn rule(library: &Library, name: &str, query: Value, actions: Value) -> Value {
    let body = json!({ "name": name, "query": query, "actions": actions });
    library.ok("POST", "/api/rules", body).await
}

async fn change(library: &Library, rule: &Value, change: Value) -> Value {
    let uri = format!("/api/rules/{}", text(&rule["id"]));
    library.ok("PUT", &uri, change).await
}

async fn apply(library: &Library) -> usize {
    rules::apply_due(&library.ctx.state().db).await.unwrap()
}

async fn made(library: &Library, uri: &str, name: &str) -> String {
    let made = library.ok("POST", uri, json!({ "name": name })).await;
    text(&made["id"]).to_string()
}

async fn labels(library: &Library, id: Uuid) -> Vec<String> {
    let found = library.get(&format!("/api/labels/documents/{id}")).await;
    let found = found.as_array().unwrap().iter();
    found.map(|l| text(&l["name"]).to_string()).collect()
}

async fn name(library: &Library, id: Uuid) -> String {
    let found = library.get(&format!("/api/documents/{id}")).await;
    text(&found["original_filename"]).to_string()
}

async fn notifications(library: &Library) -> Vec<Value> {
    let found = library.get("/api/notifications").await;
    found.as_array().unwrap().clone()
}

fn in_days(days: i64) -> String {
    (Utc::now().date_naive() + Duration::days(days)).to_string()
}

#[tokio::test]
async fn it_labels_and_files_new_documents() {
    let library = Library::new().await;
    let before = paper(&library, "a.txt", "Hóa đơn tiền điện tháng 1").await;
    let label = made(&library, "/api/labels", "Hóa đơn").await;
    let group = made(&library, "/api/groups", "Nhà").await;
    let rule = rule(
        &library,
        " Tiền điện ",
        json!({ "text": "tiền điện" }),
        json!({ "label_ids": [label], "group_ids": [group] }),
    )
    .await;
    assert_eq!(rule["name"], "Tiền điện");
    assert_eq!(
        (&rule["enabled"], &rule["existing"]),
        (&json!(true), &json!(false))
    );

    let waiting = library.add("b.txt", b"b").await;
    let other = paper(&library, "c.txt", "Biên bản họp").await;
    assert_eq!(apply(&library).await, 0);
    set_words(&library, waiting, "Hóa đơn tiền điện tháng 2").await;
    assert_eq!(apply(&library).await, 1);
    assert_eq!(apply(&library).await, 0);

    assert_eq!(labels(&library, waiting).await, ["Hóa đơn"]);
    let filed = library
        .get(&format!("/api/documents?group_ids={group}"))
        .await;
    assert_eq!(filed["documents"].as_array().unwrap().len(), 1, "{filed}");
    assert!(labels(&library, before).await.is_empty());
    assert!(labels(&library, other).await.is_empty());
    let listed = library.get("/api/rules").await;
    assert_eq!(listed[0]["applied_count"], 1);
    assert!(listed[0]["last_applied_at"].is_string());
}

#[tokio::test]
async fn what_somebody_changes_afterwards_stays() {
    let library = Library::new().await;
    let label = made(&library, "/api/labels", "Hóa đơn").await;
    let id = paper(&library, "a.txt", "Hóa đơn tiền nước").await;
    let actions = json!({ "label_ids": [label], "rename": "{name} của tôi" });
    let rule = rule(&library, "nước", json!({ "text": "tiền nước" }), actions).await;
    change(&library, &rule, json!({ "existing": true })).await;
    assert_eq!(apply(&library).await, 1);
    assert_eq!(name(&library, id).await, "a của tôi.txt");

    let uri = format!("/api/labels/documents/{id}/labels/{label}");
    library.ok("DELETE", &uri, Value::Null).await;
    let run = format!("/api/rules/{}/run", text(&rule["id"]));
    let running = library.ok("POST", &run, Value::Null).await;
    assert_eq!(running["running"], true);
    let shorter = json!({ "actions": { "label_ids": [label], "rename": "{name} - nước" } });
    change(&library, &rule, shorter).await;
    assert_eq!(apply(&library).await, 1);
    // The name was the rule's own, the missing label is somebody's wish.
    assert_eq!(name(&library, id).await, "a - nước.txt");
    assert!(labels(&library, id).await.is_empty());
    assert_eq!(library.get("/api/rules").await[0]["running"], false);

    details(&library, id, json!({ "name": "Nước tháng 3" })).await;
    let named = name(&library, id).await;
    library.ok("POST", &run, Value::Null).await;
    assert_eq!(apply(&library).await, 1);
    assert_eq!(name(&library, id).await, named);
}

#[tokio::test]
async fn names_are_made_from_what_is_known() {
    let library = Library::new().await;
    let known = library.add("scan001.pdf", b"1").await;
    set_words(&library, known, "một").await;
    let about = json!({
        "document_type": "quyết định", "document_number": "12/QĐ-UBND",
        "document_date": "2026-03-04", "correspondent": "UBND tỉnh Hà Nam",
    });
    details(&library, known, about).await;
    let query = json!({ "filters": { "document_types": ["Quyết định"] } });
    let wanted =
        json!({ "query": query, "rename": "{date} {type} {number} - {issuer} ({signer})" });
    let tried = library.ok("POST", "/api/rules/preview", wanted).await;
    assert_eq!(tried["document_count"], 1);
    let new_name = text(&tried["examples"][0]["new_name"]).to_string();
    assert!(
        new_name.starts_with("2026-03-04 Quyết định 12"),
        "{new_name}"
    );
    assert!(new_name.ends_with("UBND tỉnh Hà Nam.pdf"), "{new_name}");
    assert_eq!(name(&library, known).await, "scan001.pdf");

    for bad in ["{colour}", "{date", "Quyết định"] {
        let body = json!({ "query": query, "rename": bad });
        let status = library.status_of("POST", "/api/rules/preview", body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
    }
}

#[tokio::test]
async fn deadlines_are_read_and_told_of_in_time() {
    let library = Library::new().await;
    let far = Utc::now().date_naive() + Duration::days(60);
    let words = format!("Đề nghị báo cáo trước ngày {}.", far.format("%d/%m/%Y"));
    let id = paper(&library, "Công văn.txt", &words).await;
    let uri = format!("/api/knowledge/documents/{id}");
    assert_eq!(
        library.get(&uri).await["profile"]["due_date"],
        far.to_string()
    );

    let query = json!({ "filters": { "due_within_days": 7 } });
    let body = json!({
        "name": "Nhắc hạn", "query": query, "actions": { "notify": true }, "existing": true,
    });
    library.ok("POST", "/api/rules", body).await;
    assert_eq!(apply(&library).await, 0);

    details(&library, id, json!({ "due_date": in_days(5) })).await;
    assert_eq!(apply(&library).await, 1);
    assert_eq!(apply(&library).await, 0);
    let told = notifications(&library).await;
    assert_eq!(told.len(), 1);
    let title = text(&told[0]["title"]);
    let day = (Utc::now() + Duration::days(5))
        .format("%d/%m/%Y")
        .to_string();
    assert!(
        title.contains(&day) && title.contains("Công văn"),
        "{title}"
    );
    assert_eq!(told[0]["action_url"], format!("/documents/{id}"));

    // Another deadline is another reminder.
    details(&library, id, json!({ "due_date": in_days(6) })).await;
    assert_eq!(apply(&library).await, 1);
    // One that is past, or was taken off, is none.
    details(&library, id, json!({ "due_date": in_days(-1) })).await;
    assert_eq!(apply(&library).await, 0);
    details(&library, id, json!({ "due_date": null })).await;
    assert_eq!(apply(&library).await, 0);
    // Without one entered by hand it is again the one in the paper, and that can be taken off too.
    let shown = || async { library.get(&uri).await["profile"]["due_date"].clone() };
    assert_eq!(shown().await, far.to_string());
    details(&library, id, json!({ "due_date": null })).await;
    assert_eq!(shown().await, Value::Null);
}

#[tokio::test]
async fn many_documents_are_one_notification() {
    let library = Library::new().await;
    for n in 0..7 {
        paper(&library, &format!("{n}.txt"), "giấy mời họp").await;
    }
    let body = json!({
        "name": "Giấy mời", "query": { "text": "giấy mời" }, "actions": { "notify": true },
        "existing": true,
    });
    library.ok("POST", "/api/rules", body).await;
    assert_eq!(apply(&library).await, 7);
    let told = notifications(&library).await;
    assert_eq!(told.len(), 1);
    assert!(text(&told[0]["title"]).starts_with('7'), "{}", told[0]);
    assert_eq!(told[0]["action_url"], "/settings/rules");
}

#[tokio::test]
async fn a_rule_switched_off_waits() {
    let library = Library::new().await;
    let query = json!({ "text": "giấy mời" });
    let rule = rule(&library, "Giấy mời", query, json!({ "notify": true })).await;
    change(&library, &rule, json!({ "enabled": false })).await;
    paper(&library, "a.txt", "giấy mời họp").await;
    assert_eq!(apply(&library).await, 0);
    let on = change(&library, &rule, json!({ "enabled": true })).await;
    assert_eq!(
        (&on["name"], &on["query"]["text"]),
        (&json!("Giấy mời"), &json!("giấy mời"))
    );
    assert_eq!(apply(&library).await, 1);

    let uri = format!("/api/rules/{}", text(&rule["id"]));
    let status = library.status_of("DELETE", &uri, Value::Null).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    for (method, uri) in [
        ("DELETE", uri.clone()),
        ("PUT", uri.clone()),
        ("POST", format!("{uri}/run")),
    ] {
        let status = library.status_of(method, &uri, json!({})).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}");
    }
}

#[tokio::test]
async fn rules_that_make_no_sense_are_refused() {
    let library = Library::new().await;
    let query = json!({ "text": "hóa đơn" });
    rule(
        &library,
        "Hóa đơn",
        query.clone(),
        json!({ "notify": true }),
    )
    .await;
    let post = |body: Value| library.status_of("POST", "/api/rules", body);
    let taken = json!({ "name": "hóa ĐƠN", "query": query, "actions": { "notify": true } });
    assert_eq!(post(taken).await, StatusCode::CONFLICT);
    for (query, actions) in [
        (json!({}), json!({ "notify": true })),
        (query.clone(), json!({})),
        (query.clone(), json!({ "rename": "  " })),
        (query.clone(), json!({ "rename": "Hóa đơn" })),
        (query.clone(), json!({ "label_ids": [Uuid::new_v4()] })),
        (query.clone(), json!({ "group_ids": [Uuid::new_v4()] })),
        (
            json!({ "filters": { "due_within_days": 0 } }),
            json!({ "notify": true }),
        ),
    ] {
        let body = json!({ "name": "x", "query": query, "actions": actions });
        assert_eq!(post(body.clone()).await, StatusCode::BAD_REQUEST, "{body}");
    }
}

#[tokio::test]
async fn it_is_for_ones_own_documents() {
    let library = Library::new().await;
    let query = json!({ "text": "giấy mời" });
    let rule = rule(&library, "Giấy mời", query, json!({ "notify": true })).await;
    let id = paper(&library, "a.txt", "giấy mời họp").await;
    let db = &library.ctx.state().db;
    let auth = library.ctx.auth_helper();
    let other = auth.create_test_user().await.user_response.id;
    sqlx::query("UPDATE documents SET user_id = $2 WHERE id = $1")
        .bind(id)
        .bind(other)
        .execute(&db.pool)
        .await
        .unwrap();
    assert_eq!(apply(&library).await, 0);
    let rule: Uuid = text(&rule["id"]).parse().unwrap();
    assert!(db.list_rules(other).await.unwrap().is_empty());
    assert!(db.redo_rule(other, rule).await.unwrap().is_none());
    assert!(!db.delete_rule(other, rule).await.unwrap());
}

#[tokio::test]
async fn agents_make_them_too() {
    let library = Library::new().await;
    paper(&library, "a.txt", "giấy mời họp").await;
    let label = made(&library, "/api/labels", "Họp").await;
    let call = |tool: &'static str, arguments: Value| {
        library.ctx.mcp_call_tool(&library.token, tool, arguments)
    };
    let new = json!({
        "name": "Giấy mời", "query": { "text": "giấy mời" }, "actions": { "label_ids": [label] },
        "existing": true,
    });
    let saved = call("save_rule", new).await;
    assert_ne!(saved["isError"], true, "{saved}");
    assert_eq!(apply(&library).await, 1);
    let listed = call("list_rules", json!({})).await;
    let listed = &listed["structuredContent"]["rules"][0];
    assert_eq!(listed["applied_count"], 1, "{listed}");
    let id = listed["id"].clone();
    let off = call("save_rule", json!({ "id": id, "enabled": false })).await;
    assert_ne!(off["isError"], true, "{off}");
    let run = call("run_rule", json!({ "id": id })).await;
    assert_ne!(run["isError"], true, "{run}");
    assert_eq!(apply(&library).await, 1);
    let nameless = call("save_rule", json!({ "actions": { "notify": true } })).await;
    assert_eq!(nameless["isError"], true);
    let gone = call("delete_rule", json!({ "id": id })).await;
    assert_ne!(gone["isError"], true, "{gone}");
    let again = call("delete_rule", json!({ "id": id })).await;
    assert_eq!(again["isError"], true);
}

#[tokio::test]
async fn documents_are_found_and_sorted_by_deadline() {
    let library = Library::new().await;
    let mut ids = Vec::new();
    for (file, due) in [("a", 20), ("b", 3), ("c", -2), ("d", 0)] {
        let id = library.add(file, file.as_bytes()).await;
        details(&library, id, json!({ "due_date": in_days(due) })).await;
        ids.push(id.to_string());
    }
    let without = library.add("e", b"e").await;
    let order = |found: Value| -> Vec<String> {
        let found = found["documents"].as_array().unwrap().iter();
        found.map(|d| text(&d["id"]).to_string()).collect()
    };
    let near = "/api/documents?due_within_days=7&sort_by=due_date&sort_order=asc";
    assert_eq!(order(library.get(near).await), [&*ids[3], &*ids[1]]);
    let all = "/api/documents?sort_by=due_date&sort_order=asc";
    let all = order(library.get(all).await);
    assert_eq!(all[..4], [&*ids[2], &*ids[3], &*ids[1], &*ids[0]]);
    assert_eq!(all[4], without.to_string());
}
