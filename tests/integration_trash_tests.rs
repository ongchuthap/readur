//! The trash: a deleted document comes back as it was, whatever changed meanwhile, or goes for
//! good with its files.

use std::path::Path;

use axum::http::StatusCode;
use readur::config::LibraryConfig;
use readur::models::UserRole;
use readur::test_utils::{TestConfigBuilder, TestContext};
use serde_json::{json, Value};
use sqlx::AssertSqlSafe;
use uuid::Uuid;

#[path = "support/photo_library.rs"]
mod photo_library;
use photo_library::*;

/// Every table with a foreign key to `documents` or `photos`, with the column.
const HANGING: &str = "
    SELECT DISTINCT c.conrelid::regclass::text, a.attname::text, c.confdeltype::text
    FROM pg_constraint c JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = c.conkey[1]
    WHERE c.contype = 'f' AND c.confrelid IN ('documents'::regclass, 'photos'::regclass) ORDER BY 1, 2";

async fn sql(library: &Library, statement: &str, id: Uuid) {
    let pool = &library.ctx.state().db.pool;
    let done = sqlx::query(AssertSqlSafe(statement))
        .bind(id)
        .execute(pool)
        .await;
    done.unwrap_or_else(|e| panic!("{statement}: {e}"));
}

async fn count(library: &Library, statement: &str, id: Uuid) -> i64 {
    let pool = &library.ctx.state().db.pool;
    sqlx::query_scalar(AssertSqlSafe(statement))
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Everything the database knows of a document, by table and column.
async fn everything(library: &Library, id: Uuid) -> Vec<(String, Value)> {
    let pool = &library.ctx.state().db.pool;
    let mut tables: Vec<(String, String, String)> =
        sqlx::query_as(HANGING).fetch_all(pool).await.unwrap();
    tables.push(("documents".into(), "id".into(), String::new()));
    let mut all = Vec::new();
    for (table, column, _) in tables {
        let rows = format!(
            "SELECT COALESCE(jsonb_agg(r ORDER BY r::text), '[]') FROM (
                 SELECT to_jsonb(t) - '{{due,due_since}}'::text[] AS r FROM {table} t WHERE {column} = $1) x"
        );
        let rows: Value = sqlx::query_scalar(AssertSqlSafe(rows))
            .bind(id)
            .fetch_one(pool)
            .await
            .unwrap();
        all.push((format!("{table}.{column}"), rows));
    }
    all
}

fn library_with(days: u16, files: &Path) -> TestConfigBuilder {
    TestConfigBuilder::default()
        .with_upload_path(files.to_str().unwrap())
        .with_library(LibraryConfig {
            trash_days: days,
            ..Default::default()
        })
}

async fn delete(library: &Library, id: Uuid) {
    let status = library
        .status_of("DELETE", &format!("/api/documents/{id}"), Value::Null)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

async fn restore(library: &Library, id: Uuid) -> Value {
    library
        .ok("POST", &format!("/api/trash/{id}/restore"), Value::Null)
        .await
}

/// Gives a document a row in every table that hangs on documents.
async fn fill(library: &Library, id: Uuid, other: Uuid) {
    let link = json!({ "target_id": other, "reason": "cùng hồ sơ" });
    let uri = format!("/api/knowledge/documents/{id}/links");
    library.ok("POST", &uri, link).await;
    sql(library, "INSERT INTO document_links (user_id, source_id, target_id, origin, score)
         SELECT user_id, gen, $1, 'auto', 0.1 FROM documents,
                LATERAL (SELECT id AS gen FROM documents WHERE original_filename = 'third.txt') x WHERE id = $1", id).await;
    for statement in [
        "WITH l AS (INSERT INTO labels (user_id, name) SELECT user_id, 'nhà' FROM documents WHERE id = $1 RETURNING id)
         INSERT INTO document_labels (document_id, label_id, origin, because) SELECT $1, id, 'model', '{\"hoá đơn\",điện}' FROM l",
        "WITH l AS (INSERT INTO labels (user_id, name) SELECT user_id, 'gỡ' FROM documents WHERE id = $1 RETURNING id)
         INSERT INTO document_label_removals (document_id, label_id) SELECT $1, id FROM l",
        "WITH g AS (INSERT INTO document_groups (user_id, name) SELECT user_id, 'Hồ sơ' FROM documents WHERE id = $1 RETURNING id)
         INSERT INTO document_group_items (group_id, document_id) SELECT id, $1 FROM g",
        "INSERT INTO document_profiles (document_id, suggested_name, custom_metadata, locked_fields, document_date)
         VALUES ($1, 'Tên \"lạ\"', '{\"số\": 12345678901234567890.123456789, \"rỗng\": null}', '{document_date}', '0044-03-15 BC')",
        "WITH p AS (INSERT INTO parties (user_id, kind, name, norm) SELECT user_id, 'person', 'Nguyễn Văn A', 'nguyen van a'
                    FROM documents WHERE id = $1 RETURNING id, user_id),
              l AS (INSERT INTO document_parties (document_id, party_id, user_id, roles, origin)
                    SELECT $1, id, user_id, '{signer}', 'user' FROM p),
              e AS (INSERT INTO document_entities (document_id, user_id, kind, name, norm, party_id, bits)
                    SELECT $1, user_id, 'person', 'Nguyễn Văn A', 'nguyen van a', id, 3.3333333 FROM p),
              m AS (INSERT INTO match_decisions (user_id, document_id, kind, norm, party_id, same, clues)
                    SELECT user_id, $1, 'person', 'nguyen van a', id, TRUE, '[]' FROM p)
         INSERT INTO party_facts (user_id, party_id, field, value, document_id)
         SELECT user_id, id, 'note', 'x', $1 FROM p",
        "WITH c AS (INSERT INTO document_comments (document_id, user_id, content)
                    SELECT $1, user_id, 'Một ý' FROM documents WHERE id = $1 RETURNING id, user_id)
         INSERT INTO document_comments (id, document_id, user_id, content, parent_id)
         SELECT '00000000-0000-4000-8000-000000000001', $1, user_id, 'Trả lời', id FROM c",
        "INSERT INTO shared_links (document_id, created_by, token) SELECT $1, user_id, 'a-token' FROM documents WHERE id = $1",
        "INSERT INTO ocr_retry_history (document_id, user_id, retry_reason, priority) SELECT $1, user_id, 'manual', 5 FROM documents WHERE id = $1",
        "INSERT INTO processed_images (document_id, user_id, original_image_path, processed_image_path, image_width, image_height, file_size)
         SELECT $1, user_id, 'a', 'b', 1, 2, 3 FROM documents WHERE id = $1",
        "INSERT INTO ocr_queue (document_id, status, error_message) VALUES ($1, 'failed', 'x')",
        "INSERT INTO ai_jobs (document_id, status) VALUES ($1, 'completed')",
        "INSERT INTO document_readings (document_id, user_id, paper_number, version) SELECT $1, user_id, '12/QĐ', 1 FROM documents WHERE id = $1
         ON CONFLICT (document_id) DO UPDATE SET paper_number = '12/QĐ'",
        "INSERT INTO accepted_files (document_id, file_hash) VALUES ($1, 'abc')",
        "INSERT INTO library_findings (kind, document_id, check_id) VALUES ('missing', $1, gen_random_uuid())",
        "INSERT INTO webdav_files (user_id, webdav_path, etag, document_id) SELECT user_id, '/a', 'b', $1 FROM documents WHERE id = $1",
        "INSERT INTO failed_documents (user_id, filename, failure_reason, failure_stage, ingestion_source, existing_document_id)
         SELECT user_id, 'a', 'other', 'ingestion', 'upload', $1 FROM documents WHERE id = $1",
        "WITH r AS (INSERT INTO rules (user_id, name, query, actions) SELECT user_id, 'Luật', '{}', '{}' FROM documents WHERE id = $1 RETURNING id)
         INSERT INTO rule_runs (rule_id, document_id, applied_at, renamed_to) SELECT id, $1, '2026-01-02 03:04:05.678901+00', 'a.pdf' FROM r",
        "INSERT INTO label_checks (document_id, user_id, since) SELECT $1, user_id, '2026-01-02 03:04:05+00' FROM documents WHERE id = $1",
        "INSERT INTO document_likeness (document_id, user_id, version, words, counts, bands, marks)
         SELECT $1, user_id, 1, '{-5,7}', '{1,2}', '{-2147483648}', '{9}' FROM documents WHERE id = $1",
        "INSERT INTO documents (id, user_id, filename, original_filename, file_path, file_size, mime_type)
         SELECT x.id::uuid, user_id, 'a', 'a', 'a', 1, 'text/plain' FROM documents d,
                (VALUES ('00000000-0000-4000-8000-000000000001'), ('ffffffff-ffff-4fff-bfff-ffffffffffff')) x(id) WHERE d.id = $1",
        "INSERT INTO near_duplicates (first_id, second_id, user_id, likeness, decision)
         SELECT '00000000-0000-4000-8000-000000000001', $1, user_id, 0.987654, 'different' FROM documents WHERE id = $1
         UNION ALL SELECT $1, 'ffffffff-ffff-4fff-bfff-ffffffffffff', user_id, 0.9, NULL FROM documents WHERE id = $1",
        "UPDATE documents SET ocr_confidence = 87.654321, tags = '{a,\"b c\"}', source_metadata = '{\"a\": 1.10}',
                original_created_at = '1999-12-31 23:59:59.123456+07' WHERE id = $1",
    ] {
        sql(library, statement, id).await;
    }
}

#[tokio::test]
async fn a_restored_document_is_exactly_as_it_was() {
    let library = Library::new().await;
    let id = library.photo_of(&[face(1, 0), face(2, 0)]).await;
    library.set_text(id, 3).await;
    let other = library.add("other.txt", b"other").await;
    library.add("third.txt", b"third").await;
    fill(&library, id, other).await;

    let before = everything(&library, id).await;
    for (table, rows) in &before {
        // A new table that hangs on documents is kept in the trash by itself. Give it a row in
        // `fill`, so that this test sees that it comes back.
        assert_ne!(rows, &json!([]), "nothing in {table}");
    }

    delete(&library, id).await;
    for (table, rows) in everything(&library, id).await {
        assert_eq!(rows, json!([]), "{table} still knows the document");
    }
    let public = library
        .status_of("GET", "/api/public/shared/a-token", Value::Null)
        .await;
    assert_eq!(public, StatusCode::NOT_FOUND);

    let restored = restore(&library, id).await;
    assert_eq!(restored["left_out"], 0);
    let after = everything(&library, id).await;
    for (was, is) in before.iter().zip(&after) {
        assert_eq!(was, is);
    }
    assert_eq!(library.get("/api/trash").await["total"], 0);
    let data = format!("/api/documents/{id}/download");
    assert_eq!(
        library.raw("GET", &data, Value::Null).await.0,
        StatusCode::OK
    );
}

#[tokio::test]
async fn what_is_gone_meanwhile_is_left_out() {
    let library = Library::new().await;
    let id = library.photo_of(&[face(1, 0)]).await;
    let other = library.add("other.txt", b"other").await;
    library.add("third.txt", b"third").await;
    fill(&library, id, other).await;
    sql(
        &library,
        "WITH s AS (INSERT INTO sources (user_id, name, source_type, config)
                    SELECT user_id, 'nguồn', 'local_folder', '{}' FROM documents WHERE id = $1 RETURNING id)
         UPDATE documents SET source_id = s.id FROM s WHERE documents.id = $1",
        id,
    )
    .await;
    delete(&library, id).await;
    for statement in [
        "DELETE FROM labels WHERE user_id = $1",
        "DELETE FROM document_groups WHERE user_id = $1",
        "DELETE FROM parties WHERE user_id = $1",
        "DELETE FROM sources WHERE user_id = $1",
        "DELETE FROM face_groups WHERE user_id = $1",
    ] {
        sql(&library, statement, library.user).await;
    }
    delete(&library, other).await;

    // The label and the one taken off, the group, the party, the decision about it and the face;
    // not the link, which waits for the other document.
    assert_eq!(restore(&library, id).await["left_out"], 6);
    const KEPT: &str = "SELECT COUNT(*) FROM documents d
        JOIN document_entities e ON e.document_id = d.id AND e.party_id IS NULL
        JOIN photos p ON p.document_id = d.id AND NOT p.faces_read
        JOIN document_profiles f ON f.document_id = d.id
        WHERE d.id = $1 AND d.source_id IS NULL";
    assert_eq!(count(&library, KEPT, id).await, 1);
    assert_eq!(restore(&library, other).await["left_out"], 0);
    const LINKED: &str = "SELECT COUNT(*) FROM document_links WHERE target_id = $1";
    assert_eq!(count(&library, LINKED, other).await, 1);
}

#[tokio::test]
async fn a_document_deleted_before_an_upgrade_comes_back_after_it() {
    let library = Library::new().await;
    let id = library.photo_of(&[face(1, 0)]).await;
    let other = library.add("other.txt", b"other").await;
    library.add("third.txt", b"third").await;
    fill(&library, id, other).await;
    delete(&library, id).await;
    let pool = &library.ctx.state().db.pool;
    for statement in [
        "ALTER TABLE documents ADD COLUMN stars INT NOT NULL DEFAULT 3, DROP COLUMN file_owner",
        "ALTER TABLE document_profiles ADD COLUMN mood TEXT NOT NULL DEFAULT 'calm', DROP COLUMN signer CASCADE",
        "ALTER TABLE document_comments ADD CONSTRAINT short CHECK (content <> 'Trả lời')",
        "DROP TABLE ocr_retry_history CASCADE",
    ] {
        sqlx::query(statement).execute(pool).await.unwrap();
    }
    // The comment the new rule refuses, and the row whose table is gone.
    assert_eq!(restore(&library, id).await["left_out"], 2);
    const KEPT: &str =
        "SELECT COUNT(*) FROM documents d JOIN document_profiles p ON p.document_id = d.id
        JOIN document_comments c ON c.document_id = d.id
        WHERE d.id = $1 AND d.stars = 3 AND p.mood = 'calm' AND p.suggested_name LIKE 'Tên%'";
    assert_eq!(count(&library, KEPT, id).await, 1);
}

async fn group_of(library: &Library, photo: Uuid) -> Uuid {
    let pool = &library.ctx.state().db.pool;
    let group = sqlx::query_scalar("SELECT group_id FROM faces WHERE document_id = $1").bind(photo);
    group.fetch_one(pool).await.unwrap()
}

#[tokio::test]
async fn a_photo_in_the_trash_stays_with_its_people() {
    let library = Library::new().await;
    let photo = library.photo_of(&[face(1, 0)]).await;
    let again = library.photo_of(&[face(1, 1)]).await;
    let group = library.groups().await[0].clone();
    let uri = format!("/api/faces/groups/{}", text(&group["id"]));
    let lan = json!({ "name": "Lan" });
    library.ok("PATCH", &uri, lan).await;
    let lan = [("Lan".to_string(), "face".to_string())];

    // Changing other faces tidies up empty groups, but not the one of photos in the trash.
    delete(&library, photo).await;
    delete(&library, again).await;
    assert!(library.groups().await.is_empty());
    let stranger = library.photo_of(&[face(3, 0)]).await;
    restore(&library, again).await;
    assert_eq!(library.people_in(again).await, lan);

    // Joined with another group meanwhile, the face goes along.
    let kept = group_of(&library, stranger).await;
    let uri = format!("/api/faces/groups/{kept}/merge");
    let merge = json!({ "other_id": group["id"] });
    library.ok("POST", &uri, merge).await;
    restore(&library, photo).await;
    assert_eq!(library.people_in(photo).await, lan);
    assert_eq!(library.groups().await[0]["photo_count"], 3);

    delete(&library, photo).await;
    library
        .ctx
        .state()
        .db
        .delete_faces(library.user)
        .await
        .unwrap();
    const FACES: &str =
        "SELECT COUNT(*) FROM trashed_rows WHERE document_id = $1 AND table_name = 'faces'";
    assert_eq!(count(&library, FACES, photo).await, 0);
    restore(&library, photo).await;
    const UNREAD: &str = "SELECT COUNT(*) FROM photos WHERE document_id = $1 AND NOT faces_read";
    assert_eq!(count(&library, UNREAD, photo).await, 1);
}

#[tokio::test]
async fn unfinished_ocr_starts_again_and_finished_ocr_does_not() {
    let library = Library::new().await;
    let running = library.add("a.txt", b"a").await;
    let done = library.add("b.txt", b"b").await;
    library.set_text(done, 3).await;
    for statement in [
        "UPDATE documents SET ocr_status = 'processing' WHERE id = $1",
        "INSERT INTO ocr_queue (document_id, status, attempts, max_attempts, claim_id, worker_id, heartbeat_at)
         VALUES ($1, 'processing', 3, 3, gen_random_uuid(), 'w', NOW())",
        "INSERT INTO ai_jobs (document_id, status, claim_id) VALUES ($1, 'processing', gen_random_uuid())",
    ] {
        sql(&library, statement, running).await;
    }
    for id in [running, done] {
        delete(&library, id).await;
        restore(&library, id).await;
    }
    const WAITING: &str = "SELECT COUNT(*) FROM documents d
        JOIN ocr_queue q ON q.document_id = d.id AND q.status = 'pending' AND q.attempts = 0 AND q.claim_id IS NULL
        JOIN ai_jobs j ON j.document_id = d.id AND j.status = 'pending' AND j.claim_id IS NULL
        WHERE d.id = $1 AND d.ocr_status = 'pending'";
    assert_eq!(count(&library, WAITING, running).await, 1);
    const QUEUED: &str = "SELECT COUNT(*) FROM ocr_queue WHERE document_id = $1";
    assert_eq!(count(&library, QUEUED, done).await, 0);
}

#[tokio::test]
async fn the_same_file_in_the_library_is_named_instead() {
    let library = Library::new().await;
    let old = library.add("cũ.txt", b"same").await;
    delete(&library, old).await;
    let new = library.add("mới.txt", b"same").await;
    assert_ne!(old, new);

    let uri = format!("/api/trash/{old}/restore");
    let (status, answer) = library.call("POST", &uri, Value::Null).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let message = text(&answer["error"]);
    assert!(message.contains("mới.txt") && message.contains(&new.to_string()));

    let both = json!({ "ids": [old, Uuid::new_v4()] });
    let result = library.ok("POST", "/api/trash/restore", both).await;
    assert_eq!(result["restored"], json!([]));
    assert_eq!(result["failed"][0]["existing_document_id"], json!(new));
    assert_eq!(result["failed"][1]["existing_document_id"], Value::Null);

    delete(&library, new).await;
    restore(&library, old).await;
}

fn stored_files(library: &Library) -> usize {
    let folders = ["documents", "thumbnails"].map(|f| library.files.path().join(f));
    let files = folders.iter().filter_map(|f| std::fs::read_dir(f).ok());
    files.map(Iterator::count).sum()
}

#[tokio::test]
async fn the_trash_is_purged_with_its_files() {
    let library = Library::new().await;
    let mut ids = Vec::new();
    for n in 0..4u8 {
        ids.push(library.add(&format!("{n}.txt"), &[n]).await);
    }
    for id in &ids {
        delete(&library, *id).await;
    }
    assert_eq!(stored_files(&library), 4);
    let trash = library.get("/api/trash?limit=2").await;
    assert_eq!(
        (&trash["total"], &trash["total_size"]),
        (&json!(4), &json!(4))
    );
    assert_eq!(trash["documents"].as_array().unwrap().len(), 2);
    assert_eq!(trash["documents"][0]["name"], "3.txt");
    assert_eq!(trash["keep_days"], 30);

    let one = format!("/api/trash/{}", ids[0]);
    assert_eq!(
        library.status_of("DELETE", &one, Value::Null).await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        library.status_of("DELETE", &one, Value::Null).await,
        StatusCode::NOT_FOUND
    );
    let some = json!({ "ids": [ids[0], ids[1]] });
    assert_eq!(
        library.ok("POST", "/api/trash/purge", some).await["purged"],
        1
    );
    assert_eq!(stored_files(&library), 2);

    let state = library.ctx.state();
    let in_days = |days| chrono::Utc::now() + chrono::Duration::days(days);
    let purge = readur::services::trash::purge_expired;
    sql(
        &library,
        "UPDATE trashed_documents SET deleted_at = deleted_at - INTERVAL '5 days' WHERE id = $1",
        ids[2],
    )
    .await;
    assert_eq!(purge(state, in_days(24)).await.unwrap(), 0);
    assert_eq!(purge(state, in_days(27)).await.unwrap(), 1);
    assert_eq!(stored_files(&library), 1);
    assert_eq!(
        library.ok("DELETE", "/api/trash", Value::Null).await["purged"],
        1
    );
    assert_eq!(stored_files(&library), 0);
}

#[tokio::test]
async fn without_a_trash_documents_are_deleted_at_once() {
    let files = tempfile::tempdir().unwrap();
    let ctx = TestContext::with_config(library_with(0, files.path())).await;
    let auth = ctx.auth_helper();
    let admin = auth.create_admin_user().await;
    let token = auth.login_user(&admin.username, &admin.password).await;
    let user = admin.user_response.id;
    let library = Library {
        ctx,
        user,
        token,
        files,
    };
    let id = library.add("a.txt", b"a").await;
    let body = json!({ "document_ids": [id, Uuid::new_v4()] });
    let done = library.ok("POST", "/api/documents/bulk/delete", body).await;
    assert_eq!(
        (&done["in_trash"], &done["deleted_count"]),
        (&json!(false), &json!(1))
    );
    assert_eq!(done["total_files_deleted"], 1);
    assert_eq!(library.get("/api/trash").await["total"], 0);
    assert_eq!(stored_files(&library), 0);
}

#[tokio::test]
async fn the_trash_is_its_owners() {
    let mut library = Library::new().await;
    let id = library.add("a.txt", b"a").await;
    delete(&library, id).await;
    let auth = library.ctx.auth_helper();
    let bob = auth.create_test_user().await;
    let admin = library.token.clone();
    library.token = auth.login_user(&bob.username, &bob.password).await;

    assert_eq!(library.get("/api/trash?all_users=true").await["total"], 0);
    let uri = format!("/api/trash/{id}");
    assert_eq!(
        library.status_of("DELETE", &uri, Value::Null).await,
        StatusCode::NOT_FOUND
    );
    let uri = format!("{uri}/restore");
    assert_eq!(
        library.status_of("POST", &uri, Value::Null).await,
        StatusCode::NOT_FOUND
    );
    let ids = json!({ "ids": [id] });
    assert_eq!(
        library.ok("POST", "/api/trash/purge", ids).await["purged"],
        0
    );
    assert_eq!(
        library
            .ok("DELETE", "/api/trash?all_users=true", Value::Null)
            .await["purged"],
        0
    );

    let own = library.user;
    library.user = bob.user_response.id;
    let his = library.add("b.txt", b"b").await;
    delete(&library, his).await;
    (library.user, library.token) = (own, admin);
    assert_eq!(library.get("/api/trash").await["total"], 1);
    let all = library.get("/api/trash?all_users=true").await;
    assert_eq!(all["total"], 2);
    assert_eq!(all["documents"][0]["owner"], json!(bob.username));
    assert_eq!(
        library.ok("DELETE", "/api/trash", Value::Null).await["purged"],
        1
    );
    assert_eq!(stored_files(&library), 1);

    // Deleting the user takes what is in the trash along.
    let state = library.ctx.state();
    assert!(readur::services::users::delete(state, bob.user_response.id)
        .await
        .unwrap());
    assert_eq!(stored_files(&library), 0);
    let (count, _) = state.db.trash_size(own, UserRole::Admin).await.unwrap();
    assert_eq!(count, 0);
}

#[tokio::test]
async fn linked_documents_come_back_linked_in_either_order() {
    let library = Library::new().await;
    for (n, bulk) in [(0, true), (1, false), (2, true), (3, false)] {
        let a = library.add("a.txt", format!("a{n}").as_bytes()).await;
        let b = library.add("b.txt", format!("b{n}").as_bytes()).await;
        let uri = format!("/api/knowledge/documents/{a}/links");
        let link = json!({ "target_id": b });
        library.ok("POST", &uri, link).await;
        if bulk {
            let body = json!({ "document_ids": [a, b] });
            let done = library.ok("POST", "/api/documents/bulk/delete", body).await;
            assert_eq!(done["in_trash"], true);
            assert_eq!(done["deleted_count"], 2);
        } else {
            delete(&library, a).await;
            delete(&library, b).await;
        }
        let (first, last) = if n < 2 { (a, b) } else { (b, a) };
        const LINKS: &str =
            "SELECT COUNT(*) FROM document_links WHERE $1 IN (source_id, target_id)";
        assert_eq!(restore(&library, first).await["left_out"], 0);
        assert_eq!(count(&library, LINKS, first).await, 0);
        assert_eq!(restore(&library, last).await["left_out"], 0);
        assert_eq!(count(&library, LINKS, first).await, 1, "round {n}");
    }
}
