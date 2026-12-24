//! Saved filters: groups that fill themselves.

use axum::http::StatusCode;
use serde_json::{json, Value};
use uuid::Uuid;

#[path = "support/photo_library.rs"]
mod photo_library;
use photo_library::*;

async fn decision(library: &Library, file: &str, date: &str) -> Uuid {
    let id = library.add(file, file.as_bytes()).await;
    let details = json!({ "document_type": "Quyết định", "document_date": date });
    let uri = format!("/api/knowledge/documents/{id}");
    library.ok("PATCH", &uri, details).await;
    id
}

async fn save(library: &Library, name: &str, query: Value) -> Value {
    let body = json!({ "name": name, "query": query });
    library.ok("POST", "/api/saved-filters", body).await
}

async fn ids(library: &Library, filter: &Value) -> Vec<Uuid> {
    let uri = format!("/api/saved-filters/{}/documents", text(&filter["id"]));
    let found = library.get(&uri).await;
    let documents = found["documents"].as_array().unwrap();
    documents
        .iter()
        .map(|d| text(&d["id"]).parse().unwrap())
        .collect()
}

#[tokio::test]
async fn a_saved_filter_fills_itself() {
    let library = Library::new().await;
    let old = decision(&library, "a.txt", "2025-01-02").await;
    let query = json!({
        "sort_by": "document_date",
        "filters": { "document_types": ["Quyết định"] },
    });
    let filter = save(&library, " Quyết định ", query).await;
    assert_eq!(filter["name"], "Quyết định");
    assert_eq!(filter["document_count"], 1);
    assert_eq!(
        filter["query"]["filters"]["document_types"][0],
        "Quyết định"
    );

    let new = decision(&library, "b.txt", "2026-01-02").await;
    let listed = library.get("/api/saved-filters").await;
    assert_eq!(listed[0]["document_count"], 2);
    assert_eq!(ids(&library, &filter).await, [new, old]);
}

#[tokio::test]
async fn windows_of_days_move_with_today() {
    let library = Library::new().await;
    let today = chrono::Utc::now().date_naive();
    let day = |ago: i64| (today - chrono::Duration::days(ago)).to_string();
    let recent = decision(&library, "a.txt", &day(3)).await;
    let past = decision(&library, "b.txt", &day(40)).await;
    let future = decision(&library, "c.txt", &day(-30)).await;
    sqlx::query("UPDATE documents SET created_at = NOW() - INTERVAL '40 days' WHERE id <> $1")
        .bind(future)
        .execute(&library.ctx.state().db.pool)
        .await
        .unwrap();
    let dated = save(
        &library,
        "ngày",
        json!({ "filters": { "dated_within_days": 30 } }),
    )
    .await;
    assert_eq!(ids(&library, &dated).await, [recent]);
    let added = save(
        &library,
        "thêm",
        json!({ "filters": { "added_within_days": 30 } }),
    )
    .await;
    assert_eq!(ids(&library, &added).await, [future]);
    let longer = json!({ "query": { "filters": { "dated_within_days": 60 } } });
    let uri = format!("/api/saved-filters/{}", text(&dated["id"]));
    let changed = library.ok("PUT", &uri, longer).await;
    assert_eq!(
        (changed["name"].as_str(), changed["document_count"].as_i64()),
        (Some("ngày"), Some(2))
    );
    assert!(ids(&library, &dated).await.contains(&past));
}

#[tokio::test]
async fn formats_go_by_family() {
    let library = Library::new().await;
    let mut kept = Vec::new();
    for (n, mime) in [
        "application/pdf",
        "image/heic",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "application/vnd.ms-excel",
        "text/csv",
        "application/json",
        "application/zip",
        "application/octet-stream",
    ]
    .into_iter()
    .enumerate()
    {
        let id = library.add(&format!("{n}.x"), &[n as u8 + 1; 9]).await;
        sqlx::query("UPDATE documents SET mime_type = $2 WHERE id = $1")
            .bind(id)
            .bind(mime)
            .execute(&library.ctx.state().db.pool)
            .await
            .unwrap();
        kept.push(id);
    }
    for (types, expected) in [
        ("pdf", vec![0]),
        ("image", vec![1]),
        ("office", vec![2, 3]),
        ("text", vec![4, 5]),
        ("other", vec![6, 7]),
        ("pdf,text", vec![0, 4, 5]),
        ("pdf,image,office,text,other", (0..8).collect()),
    ] {
        let uri = format!("/api/documents?sort_order=asc&file_types={types}");
        let found = library.get(&uri).await;
        let found: Vec<Uuid> = found["documents"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| text(&d["id"]).parse().unwrap())
            .collect();
        let expected: Vec<Uuid> = expected.into_iter().map(|n: usize| kept[n]).collect();
        assert_eq!(found, expected, "{types}");
    }
    let uri = "/api/documents?file_types=pdf,zip";
    let status = library.status_of("GET", uri, Value::Null).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn names_are_unique_and_filters_make_sense() {
    let library = Library::new().await;
    let query = json!({ "text": "hóa đơn" });
    let filter = save(&library, "Hóa đơn", query.clone()).await;
    let post = |body: Value| library.status_of("POST", "/api/saved-filters", body);
    let taken = json!({ "name": "hóa ĐƠN", "query": query });
    assert_eq!(post(taken).await, StatusCode::CONFLICT);
    for bad in [
        json!({}),
        json!({ "text": "  " }),
        json!({ "filters": { "ocr_status": "sideways" } }),
        json!({ "filters": { "added_within_days": 0 } }),
        json!({ "filters": { "tags": ["a"] } }),
        json!({ "filters": { "group_ids": [Uuid::new_v4(), Uuid::new_v4()] } }),
    ] {
        let body = json!({ "name": "x", "query": bad });
        assert_eq!(post(body.clone()).await, StatusCode::BAD_REQUEST, "{body}");
    }
    let unknown = json!({ "name": "x", "query": { "filters": { "colour": "red" } } });
    assert_eq!(post(unknown).await, StatusCode::UNPROCESSABLE_ENTITY);

    let uri = format!("/api/saved-filters/{}", text(&filter["id"]));
    assert_eq!(
        library.status_of("DELETE", &uri, Value::Null).await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        library.status_of("DELETE", &uri, Value::Null).await,
        StatusCode::NOT_FOUND
    );
    let gone = format!("{uri}/documents");
    assert_eq!(
        library.status_of("GET", &gone, Value::Null).await,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn another_user_sees_none_of_it() {
    let library = Library::new().await;
    let filter = save(&library, "của tôi", json!({ "text": "điện" })).await;
    let db = &library.ctx.state().db;
    let other = library
        .ctx
        .auth_helper()
        .create_test_user()
        .await
        .user_response
        .id;
    let id: Uuid = text(&filter["id"]).parse().unwrap();
    assert!(db.list_saved_filters(other).await.unwrap().is_empty());
    assert!(db.saved_filter(other, id).await.unwrap().is_none());
    assert!(!db.delete_saved_filter(other, id).await.unwrap());
}

#[tokio::test]
async fn agents_reach_them_too() {
    let library = Library::new().await;
    let kept = decision(&library, "a.txt", "2025-01-02").await;
    library.add("b.txt", b"b").await;
    let call = |tool: &'static str, arguments: Value| {
        library.ctx.mcp_call_tool(&library.token, tool, arguments)
    };
    let query = json!({ "filters": { "document_types": ["quyết định"] } });
    let saved = call(
        "save_filter",
        json!({ "name": "Quyết định", "query": query }),
    )
    .await;
    assert_ne!(saved["isError"], true, "{saved}");
    let id = library.get("/api/saved-filters").await[0]["id"].clone();
    let opened = call("open_saved_filter", json!({ "id": id }))
        .await
        .to_string();
    assert!(opened.contains(&kept.to_string()), "{opened}");
    assert!(!opened.contains("b.txt"), "{opened}");
    let gone = call("delete_saved_filter", json!({ "id": id })).await;
    assert_ne!(gone["isError"], true, "{gone}");
    let again = call("delete_saved_filter", json!({ "id": id })).await;
    assert_eq!(again["isError"], true);
}
