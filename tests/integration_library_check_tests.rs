//! The library check: missing, damaged and left over files, and what can be done about each.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use axum::http::{Request, StatusCode};
use readur::models::UserRole;
use serde_json::{json, Value};
use tower::util::ServiceExt;
use uuid::Uuid;

#[path = "support/photo_library.rs"]
mod photo_library;
use photo_library::*;

/// Does a whole check now.
async fn check(library: &Library) -> Value {
    let state = library.ctx.state();
    let run = state.db.begin_library_check(false).await.unwrap().unwrap();
    readur::services::library_check::perform(state, &run).await;
    let check = library.get("/api/library/check").await;
    assert_eq!(check["run"]["state"], "finished");
    check
}

async fn findings(library: &Library, kind: &str) -> Vec<Value> {
    let found = library
        .get(&format!("/api/library/findings?kind={kind}"))
        .await;
    let findings = found["findings"].as_array().unwrap().clone();
    assert_eq!(found["total"], findings.len());
    findings
}

async fn stored(library: &Library, id: Uuid) -> PathBuf {
    let db = &library.ctx.state().db;
    db.stored_file(id).await.unwrap().unwrap().file_path.into()
}

async fn send_file(library: &Library, finding: &Value, data: &[u8]) -> StatusCode {
    let mut body =
        b"--XX\r\nContent-Disposition: form-data; name=\"file\"; filename=\"x\"\r\n\r\n".to_vec();
    body.extend_from_slice(data);
    body.extend_from_slice(b"\r\n--XX--\r\n");
    let request = Request::builder()
        .method("POST")
        .uri(format!(
            "/api/library/findings/{}/file",
            text(&finding["id"])
        ))
        .header("authorization", format!("Bearer {}", library.token))
        .header("content-type", "multipart/form-data; boundary=XX")
        .body(axum::body::Body::from(body))
        .unwrap();
    let response = library.ctx.app().clone().oneshot(request).await.unwrap();
    response.status()
}

async fn notices(library: &Library, user: Uuid) -> Vec<String> {
    let db = &library.ctx.state().db;
    let told = db.get_user_notifications(user, 50, 0).await.unwrap();
    told.into_iter().map(|n| n.message).collect()
}

fn write_old(library: &Library, path: &str) -> PathBuf {
    let file = library.files.path().join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, b"left").unwrap();
    let days_ago = SystemTime::now() - Duration::from_secs(3 * 24 * 60 * 60);
    let opened = std::fs::File::options().write(true).open(&file).unwrap();
    opened.set_modified(days_ago).unwrap();
    file
}

#[tokio::test]
async fn missing_and_damaged_files_are_found_and_put_back() {
    let library = Library::new().await;
    library.add("good.txt", b"good").await;
    let missing = library.add("missing.txt", b"missing").await;
    let damaged = library.add("damaged.txt", b"damaged").await;
    let cut = library.add("cut.txt", b"cut off").await;
    std::fs::remove_file(stored(&library, missing).await).unwrap();
    std::fs::write(stored(&library, damaged).await, b"dAmaged").unwrap();
    std::fs::write(stored(&library, cut).await, b"cut").unwrap();

    let found = check(&library).await;
    assert_eq!(
        (&found["missing"], &found["damaged"]),
        (&json!(1), &json!(2))
    );
    assert_eq!(found["run"]["files_checked"], 4);
    let lost = findings(&library, "missing").await;
    assert_eq!(lost[0]["document_id"], json!(missing));
    let bad = findings(&library, "damaged").await;
    assert_eq!(bad[0]["name"], "cut.txt");
    assert_eq!(
        (&bad[0]["expected_size"], &bad[0]["found_size"]),
        (&json!(7), &json!(3))
    );
    let told = notices(&library, library.user).await;
    assert_eq!(
        told,
        ["Lần kiểm tra vừa rồi thấy 1 tệp bị mất, 2 tệp bị hỏng."]
    );

    // Nothing new, nothing said.
    check(&library).await;
    assert_eq!(notices(&library, library.user).await.len(), 1);

    assert_eq!(
        send_file(&library, &lost[0], b"Missing").await,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        send_file(&library, &lost[0], b"missing").await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        send_file(&library, &bad[1], b"damaged").await,
        StatusCode::NO_CONTENT
    );
    let download = format!("/api/documents/{missing}/download");
    assert_eq!(
        library.raw("GET", &download, Value::Null).await.2,
        b"missing"
    );
    // Put back by hand, from a backup.
    std::fs::write(stored(&library, cut).await, b"cut off").unwrap();
    let found = check(&library).await;
    assert_eq!(
        (&found["missing"], &found["damaged"]),
        (&json!(0), &json!(0))
    );
}

#[tokio::test]
async fn a_file_that_was_missing_when_opened_is_found_once_it_is_back() {
    let library = Library::new().await;
    let id = library.add("a.txt", b"a").await;
    let path = stored(&library, id).await;
    std::fs::remove_file(&path).unwrap();
    let uri = format!("/api/documents/{id}/download");
    assert_ne!(
        library.raw("GET", &uri, Value::Null).await.0,
        StatusCode::OK
    );
    std::fs::write(&path, b"a").unwrap();
    assert_eq!(
        library.raw("GET", &uri, Value::Null).await.0,
        StatusCode::OK
    );
}

#[tokio::test]
async fn a_changed_file_can_be_accepted_until_it_changes_again() {
    let library = Library::new().await;
    let id = library.add("photo.txt", b"as received").await;
    let path = stored(&library, id).await;
    std::fs::write(&path, b"turned upright").unwrap();
    check(&library).await;
    let finding = findings(&library, "damaged").await[0].clone();
    let uri = format!("/api/library/findings/{}/accept", text(&finding["id"]));
    library.ok("POST", &uri, Value::Null).await;
    assert_eq!(check(&library).await["damaged"], 0);
    let one = format!("/api/documents/{id}/validate");
    let issues = library.get(&one).await["issues"].to_string();
    assert!(!issues.contains("File"), "{issues}");

    std::fs::write(&path, b"turned uprighT").unwrap();
    assert_eq!(check(&library).await["damaged"], 1);
    let issues = library.get(&one).await["issues"].to_string();
    assert!(issues.contains("File size mismatch"), "{issues}");
}

#[tokio::test]
async fn left_over_files_are_listed_and_deleted_only_on_request() {
    let library = Library::new().await;
    let trashed = library.add("trash.txt", b"trash").await;
    let kept = stored(&library, trashed).await;
    let opened = std::fs::File::options().write(true).open(&kept).unwrap();
    opened
        .set_modified(SystemTime::now() - Duration::from_secs(400_000))
        .unwrap();
    library
        .ok("DELETE", &format!("/api/documents/{trashed}"), Value::Null)
        .await;
    let left = write_old(&library, &format!("documents/{}.pdf", Uuid::new_v4()));
    let taken = write_old(&library, &format!("documents/{}.pdf", Uuid::new_v4()));

    let found = check(&library).await;
    assert_eq!(
        (&found["left_over"], &found["left_over_size"]),
        (&json!(2), &json!(8))
    );
    assert!(left.exists());
    let ids: Vec<Value> = findings(&library, "left_over")
        .await
        .iter()
        .map(|f| f["id"].clone())
        .collect();
    // Meanwhile a document got one of them.
    let owner = library.add("owner.txt", b"owner").await;
    sqlx::query("UPDATE documents SET file_path = $2 WHERE id = $1")
        .bind(owner)
        .bind(taken.to_str().unwrap())
        .execute(&library.ctx.state().db.pool)
        .await
        .unwrap();
    let body = json!({ "ids": ids });
    let answer = library
        .ok("POST", "/api/library/left-over/remove", body)
        .await;
    assert_eq!(answer, json!({ "removed": 1, "kept": 1 }));
    assert!(!left.exists() && taken.exists() && kept.exists());
    assert_eq!(
        notices(&library, library.user).await,
        ["Lần kiểm tra vừa rồi thấy 2 tệp thừa."]
    );
}

#[tokio::test]
async fn missing_thumbnails_are_made_again() {
    let library = Library::new().await;
    let photo = library.add("a.jpg", &jpeg(&scene(1))).await;
    library.read_all().await;
    let thumbnails = library.files.path().join("thumbnails");
    let large = thumbnails.join(format!("{photo}_photo_large.jpg"));
    std::fs::remove_file(&large).unwrap();
    assert_eq!(check(&library).await["run"]["pictures_made"], 1);
    assert!(large.exists());
    assert_eq!(check(&library).await["run"]["pictures_made"], 0);
}

#[tokio::test]
async fn one_check_at_a_time_and_it_can_be_stopped() {
    let library = Library::new().await;
    for n in 0..40u8 {
        library.add(&format!("{n}.txt"), &[n]).await;
    }
    let (status, run) = library.call("POST", "/api/library/check", json!({})).await;
    assert_eq!(
        (status, &run["files_total"]),
        (StatusCode::ACCEPTED, &json!(40))
    );
    let again = library
        .status_of("POST", "/api/library/check", json!({}))
        .await;
    assert_eq!(again, StatusCode::CONFLICT);
    for _ in 0..100 {
        if library.get("/api/library/check").await["run"]["state"] != "running" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let done = library.get("/api/library/check").await;
    assert_eq!(done["run"]["state"], "finished");
    let stop = library
        .status_of("DELETE", "/api/library/check", Value::Null)
        .await;
    assert_eq!(stop, StatusCode::NOT_FOUND);

    // Asked to stop before it looks at the first file.
    let state = library.ctx.state();
    let run = state.db.begin_library_check(false).await.unwrap().unwrap();
    let stop = library
        .status_of("DELETE", "/api/library/check", Value::Null)
        .await;
    assert_eq!(stop, StatusCode::ACCEPTED);
    readur::services::library_check::perform(state, &run).await;
    let stopped = library.get("/api/library/check").await;
    assert_eq!(stopped["run"]["state"], "stopped");
    assert!(stopped["run"]["files_checked"].as_i64().unwrap() < 40);

    // One whose server went away does not block the next.
    state.db.begin_library_check(false).await.unwrap().unwrap();
    sqlx::query("UPDATE library_checks SET heartbeat_at = NOW() - INTERVAL '3 minutes' WHERE state = 'running'")
        .execute(&state.db.pool)
        .await
        .unwrap();
    assert_eq!(
        library.get("/api/library/check").await["run"]["state"],
        "failed"
    );
    check(&library).await;
}

#[tokio::test]
async fn findings_are_their_owners() {
    let mut library = Library::new().await;
    let auth = library.ctx.auth_helper();
    let bob = auth.create_test_user().await;
    let bobs = bob.user_response.id;
    let mine = library.add("mine.txt", b"mine").await;
    let (admin, own_token) = (library.user, library.token.clone());
    library.user = bobs;
    let his = library.add("his.txt", b"his").await;
    for id in [mine, his] {
        std::fs::remove_file(stored(&library, id).await).unwrap();
    }
    write_old(&library, &format!("documents/{}.pdf", Uuid::new_v4()));
    check(&library).await;
    let all = findings(&library, "missing").await;
    assert_eq!(all.len(), 2);
    let of = |id: Uuid| {
        all.iter()
            .find(|f| f["document_id"] == json!(id))
            .unwrap()
            .clone()
    };

    library.token = auth.login_user(&bob.username, &bob.password).await;
    let seen = library.get("/api/library/findings").await;
    assert_eq!(seen["total"], 1);
    assert_eq!(seen["findings"][0]["document_id"], json!(his));
    let counts = library.get("/api/library/check").await;
    assert_eq!(
        (&counts["missing"], &counts["left_over"]),
        (&json!(1), &json!(0))
    );
    assert_eq!(
        send_file(&library, &of(mine), b"mine").await,
        StatusCode::NOT_FOUND
    );
    for (method, uri) in [
        ("POST", "/api/library/check"),
        ("DELETE", "/api/library/check"),
        ("POST", "/api/library/left-over/remove"),
    ] {
        let status = library.status_of(method, uri, json!({ "ids": [] })).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
    }
    assert_eq!(
        send_file(&library, &of(his), b"his").await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        notices(&library, bobs).await,
        ["Lần kiểm tra vừa rồi thấy 1 tệp bị mất."]
    );
    library.token = own_token;
    let count = library
        .ctx
        .state()
        .db
        .count_findings(admin, UserRole::User)
        .await
        .unwrap();
    assert_eq!(count, (1, 0, 0, 0));
}
