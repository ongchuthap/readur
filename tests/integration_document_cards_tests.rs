//! What a document's card needs: its first page, and one line about it.

use axum::http::StatusCode;
use serde_json::{json, Value};
use uuid::Uuid;

use readur::photos::exif::samples;

#[path = "support/photo_library.rs"]
mod photo_library;
use photo_library::*;

/// One tall green page.
const PDF: &[u8] = b"%PDF-1.4
1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj
2 0 obj << /Type /Pages /Count 1 /Kids [3 0 R] >> endobj
3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 100 200] /Resources << >> /Contents 4 0 R >> endobj
4 0 obj << /Length 29 >> stream
0 1 0 rg 0 0 100 200 re f    
endstream endobj
trailer << /Size 5 /Root 1 0 R >>
%%EOF
";

async fn set_type(library: &Library, id: Uuid, mime_type: &str) {
    sqlx::query("UPDATE documents SET mime_type = $2 WHERE id = $1")
        .bind(id)
        .bind(mime_type)
        .execute(&library.ctx.state().db.pool)
        .await
        .unwrap();
}

async fn page_of(library: &Library, id: Uuid) -> (StatusCode, Vec<u8>) {
    let uri = format!("/api/documents/{id}/thumbnail?size=page");
    let (status, _, data) = library.raw("GET", &uri, Value::Null).await;
    (status, data)
}

#[tokio::test]
async fn a_card_gets_the_first_page_large_enough_to_read() {
    let library = Library::new().await;
    let paper = library.add("giay.pdf", PDF).await;
    set_type(&library, paper, "application/pdf").await;
    let (status, data) = page_of(&library, paper).await;
    assert_eq!(status, StatusCode::OK);
    let page = image::load_from_memory(&data).unwrap().to_rgb8();
    assert_eq!(page.dimensions(), (360, 720));
    let [r, g, b] = page.get_pixel(180, 360).0;
    assert!(g > 200 && r < 60 && b < 60, "{r} {g} {b}");

    // A picture keeps its own size when that is smaller.
    let photo = library.add("canh.jpg", &jpeg(&scene(1))).await;
    let (_, data) = page_of(&library, photo).await;
    assert_eq!(image::load_from_memory(&data).unwrap().width(), 640);
    let (_, _, small) = library
        .raw(
            "GET",
            &format!("/api/documents/{photo}/thumbnail"),
            Value::Null,
        )
        .await;
    assert_eq!(image::load_from_memory(&small).unwrap().width(), 200);
}

#[tokio::test]
async fn a_format_without_a_page_says_so() {
    let library = Library::new().await;
    let table = library.add("so.csv", b"a,b\n1,2\n").await;
    set_type(&library, table, "text/csv").await;
    assert_eq!(page_of(&library, table).await.0, StatusCode::NOT_FOUND);
    let broken = library.add("hong.pdf", b"%PDF-1.4 not really").await;
    set_type(&library, broken, "application/pdf").await;
    assert_eq!(page_of(&library, broken).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_page_goes_with_its_document() {
    let library = Library::new().await;
    let id = library.add("canh.jpg", &jpeg(&scene(1))).await;
    assert_eq!(page_of(&library, id).await.0, StatusCode::OK);
    let kept = library
        .ctx
        .state()
        .file_service
        .get_thumbnails_path()
        .join(format!("{id}_page.jpg"));
    assert!(kept.exists());
    library
        .ok("DELETE", &format!("/api/documents/{id}"), Value::Null)
        .await;
    assert!(kept.exists(), "it can still be restored");
    library.ok("DELETE", "/api/trash", Value::Null).await;
    assert!(!kept.exists());
}

#[tokio::test]
async fn lists_and_searches_say_who_and_when() {
    let library = Library::new().await;
    let paper = library.add("page.jpg", &jpeg(&page())).await;
    let photo = library
        .add("IMG_0001.jpg", &samples::iphone_jpeg(&scene(1)))
        .await;
    library.read_all().await;
    library.set_text(paper, 80).await;
    let profile = json!({ "correspondent": "Điện lực Đống Đa", "document_type": "Hoá đơn", "document_date": "2026-11-03" });
    library
        .ok(
            "PATCH",
            &format!("/api/knowledge/documents/{paper}"),
            profile,
        )
        .await;

    let listed = library.get("/api/documents").await;
    let found = library.get("/api/search?query=chữ").await;
    let glance = |page: &Value, id: Uuid| {
        let documents = page["documents"].as_array().unwrap();
        let of = documents.iter().find(|d| d["id"] == json!(id)).unwrap();
        of["glance"].clone()
    };
    for page in [&listed, &found] {
        let paper = glance(page, paper);
        assert_eq!(paper["correspondent"], "Điện lực Đống Đa");
        assert_eq!(paper["document_type"], "Hoá đơn");
        assert_eq!(paper["document_date"], "2026-11-03");
        assert_eq!(
            (&paper["is_photo"], &paper["width"]),
            (&json!(false), &json!(800))
        );
        assert_eq!(paper["taken_at"], Value::Null, "a scan has no moment");
    }
    let photo = glance(&listed, photo);
    assert_eq!(photo["is_photo"], true);
    assert_eq!(photo["taken_at"], "2024-05-15T14:30:22");
    assert_eq!(photo["place"], "Hoàn Kiếm", "short, without its province");
}

#[tokio::test]
async fn recent_order_puts_whoever_turns_up_lately_first() {
    let library = Library::new().await;
    let mut ids = Vec::new();
    for name in ["Lê An", "Trần Bình", "Phạm Chi"] {
        let made = json!({ "kind": "person", "name": name });
        ids.push(library.ok("POST", "/api/parties", made).await["id"].clone());
    }
    let link = |document: Uuid, party: Value| {
        let uri = format!("/api/parties/documents/{document}/{}", text(&party));
        let library = &library;
        async move { library.ok("PUT", &uri, json!({})).await }
    };
    // Bình was in two papers years ago, Chi in one just now.
    for n in 2..4 {
        let old = library.add(&format!("{n}.jpg"), &jpeg(&scene(n))).await;
        sqlx::query("UPDATE documents SET created_at = NOW() - INTERVAL '3 years' WHERE id = $1")
            .bind(old)
            .execute(&library.ctx.state().db.pool)
            .await
            .unwrap();
        link(old, ids[1].clone()).await;
    }
    let new = library.add("moi.jpg", &jpeg(&scene(5))).await;
    link(new, ids[2].clone()).await;

    let names = |page: Value| -> Vec<String> {
        let parties = page["parties"].as_array().unwrap();
        parties.iter().map(|p| text(&p["name"])).collect()
    };
    let recent = names(library.get("/api/parties?order=recent").await);
    assert_eq!(recent, ["Phạm Chi", "Trần Bình", "Lê An"]);
    let by_name = names(library.get("/api/parties").await);
    assert_eq!(by_name, ["Lê An", "Trần Bình", "Phạm Chi"]);
}
