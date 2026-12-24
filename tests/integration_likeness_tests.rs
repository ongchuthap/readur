//! Similar documents, and papers that may be stored twice.

use axum::http::StatusCode;
use serde_json::{json, Value};
use uuid::Uuid;

use readur::services::likeness::worker::look;

#[path = "support/papers.rs"]
mod papers;
#[path = "support/photo_library.rs"]
mod photo_library;
use papers::{decision_text, electricity, scanned, Dice};
use photo_library::*;

const NEAR: &str = "/api/documents/duplicates/near";

/// Stores the text recognition found in a document and compares it.
async fn read(library: &Library, id: Uuid, text: &str) {
    let db = &library.ctx.state().db;
    sqlx::query("UPDATE documents SET ocr_text = $2, ocr_status = 'completed' WHERE id = $1")
        .bind(id)
        .bind(text)
        .execute(&db.pool)
        .await
        .unwrap();
    db.read_document_names(id, None).await.unwrap();
    while look(db).await.unwrap() > 0 {}
}

async fn store(library: &Library, name: &str, text: &str) -> Uuid {
    let id = library.add(name, name.as_bytes()).await;
    read(library, id, text).await;
    id
}

/// The pairs waiting for an answer, each with its smaller ID first.
async fn pairs(library: &Library) -> Vec<[Uuid; 2]> {
    let found = library.get(NEAR).await;
    let pairs = found["pairs"].as_array().unwrap();
    assert_eq!(found["total"], pairs.len());
    let id = |document: &Value| text(&document["id"]).parse().unwrap();
    let pairs = pairs
        .iter()
        .map(|p| pair(id(&p["first"]), id(&p["second"])));
    pairs.collect()
}

fn pair(a: Uuid, b: Uuid) -> [Uuid; 2] {
    let mut pair = [a, b];
    pair.sort();
    pair
}

fn listed(found: &Value, list: &str) -> Vec<Uuid> {
    let list = found[list].as_array().unwrap().iter();
    list.map(|s| text(&s["document"]["id"]).parse().unwrap())
        .collect()
}

fn bill(month: usize) -> String {
    let mut dice = Dice::new(month as u64);
    electricity(
        &mut dice,
        "Công ty Điện lực Ba Đình",
        month,
        2026,
        "Lê Thị Lan",
    )
}

fn praise(number: usize, who: &str) -> String {
    decision_text(
        "Uỷ ban nhân dân tỉnh Sông Lam",
        &format!("{number}/QĐ-UBND"),
        "ngày 03 tháng 04 năm 2026",
        "Về việc khen thưởng thành tích xuất sắc",
        &format!("Tặng Bằng khen cho ông (bà) {who}"),
        "Trần Văn Minh",
        "Xét thành tích công tác",
    )
}

#[tokio::test]
async fn one_paper_read_twice_is_found() {
    let library = Library::new().await;
    let mut dice = Dice::new(5);
    let clean = bill(3);
    let file = store(&library, "bill.pdf", &clean).await;
    let scan = store(&library, "scan.jpg", &scanned(&mut dice, &clean, 0.02)).await;
    assert_eq!(pairs(&library).await, [pair(file, scan)]);

    let found = library.get(&format!("/api/documents/{scan}/similar")).await;
    assert_eq!(found["ready"], true);
    assert_eq!(listed(&found, "same_paper"), [file]);
    assert!(listed(&found, "similar").is_empty());
}

#[tokio::test]
async fn papers_of_one_form_are_not_a_pair() {
    let library = Library::new().await;
    let mut dice = Dice::new(6);
    let march = store(&library, "march.pdf", &bill(3)).await;
    let april = store(&library, "april.pdf", &scanned(&mut dice, &bill(4), 0.02)).await;
    for (n, number, who) in [(1, 125, "Phạm Thu Hương"), (2, 126, "Đỗ Minh Quân")] {
        store(&library, &format!("{n}.pdf"), &praise(number, who)).await;
    }
    store(&library, "3.pdf", &praise(127, "Phạm Thu Hương")).await;
    assert_eq!(pairs(&library).await, Vec::<[Uuid; 2]>::new());

    // But they are alike.
    let found = library
        .get(&format!("/api/documents/{march}/similar"))
        .await;
    assert_eq!(listed(&found, "similar")[0], april, "{found}");
}

#[tokio::test]
async fn new_text_is_compared_anew_and_answers_are_kept() {
    let library = Library::new().await;
    let a = store(&library, "a.pdf", &bill(3)).await;
    let b = store(&library, "b.pdf", &bill(3)).await;
    assert_eq!(pairs(&library).await, [pair(a, b)]);
    read(&library, b, &bill(4)).await;
    assert!(pairs(&library).await.is_empty());
    read(&library, b, &bill(3)).await;
    assert_eq!(pairs(&library).await, [pair(a, b)]);

    let decision = json!({ "first_id": b, "second_id": a, "decision": "different" });
    let decided = library.status_of("PUT", NEAR, decision).await;
    assert_eq!(decided, StatusCode::NO_CONTENT);
    assert!(pairs(&library).await.is_empty());
    read(&library, a, &format!("{} ", bill(3))).await;
    assert!(pairs(&library).await.is_empty());
    for id in [a, b] {
        library.get(&format!("/api/documents/{id}")).await;
    }
    let unknown = json!({ "first_id": a, "second_id": Uuid::new_v4(), "decision": "same" });
    let unknown = library.status_of("PUT", NEAR, unknown).await;
    assert_eq!(unknown, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn short_and_badly_read_texts_take_no_part() {
    let library = Library::new().await;
    for name in ["a.txt", "b.txt"] {
        store(&library, name, "Danh sách đi chợ: thịt bò, cà rốt").await;
    }
    let blurred = store(&library, "c.jpg", &bill(3)).await;
    let clear = store(&library, "d.jpg", &bill(3)).await;
    assert_eq!(pairs(&library).await, [pair(blurred, clear)]);
    let pool = &library.ctx.state().db.pool;
    let unsure = "UPDATE documents SET ocr_confidence = 31 WHERE id = $1";
    sqlx::query(unsure)
        .bind(blurred)
        .execute(pool)
        .await
        .unwrap();
    read(&library, blurred, &format!("{} ", bill(3))).await;
    assert!(pairs(&library).await.is_empty());
}

#[tokio::test]
async fn similar_documents_leave_out_linked_ones() {
    let library = Library::new().await;
    let mut dice = Dice::new(9);
    let mut kinds: Vec<(usize, Uuid)> = Vec::new();
    for n in 0..4 {
        for kind in [2, 6, 10] {
            let made = papers::paper(&mut dice, kind);
            let id = store(&library, &format!("{kind}-{n}.pdf"), &made.text).await;
            kinds.push((kind, id));
        }
    }
    let (kind, first) = kinds[1];
    let uri = format!("/api/documents/{first}/similar");
    let found = listed(&library.get(&uri).await, "similar");
    let of_kind = |id: &Uuid| kinds.iter().any(|(k, other)| other == id && *k == kind);
    assert!(
        found.len() >= 3 && found[..3].iter().all(of_kind),
        "{found:?}"
    );

    let link = json!({ "target_id": found[0] });
    let links = format!("/api/knowledge/documents/{first}/links");
    library.ok("POST", &links, link).await;
    assert!(!listed(&library.get(&uri).await, "similar").contains(&found[0]));
}

#[tokio::test]
async fn nobody_sees_the_documents_of_others() {
    let mut library = Library::new().await;
    let a = store(&library, "a.pdf", &bill(3)).await;
    let b = store(&library, "b.pdf", &bill(3)).await;
    let auth = library.ctx.auth_helper();
    let other = auth.create_test_user().await;
    library.token = auth.login_user(&other.username, &other.password).await;
    library.user = other.user_response.id;
    let own = store(&library, "own.pdf", &bill(3)).await;

    assert!(pairs(&library).await.is_empty());
    let found = library.get(&format!("/api/documents/{own}/similar")).await;
    assert!(listed(&found, "similar").is_empty() && listed(&found, "same_paper").is_empty());
    let uri = format!("/api/documents/{a}/similar");
    let status = library.status_of("GET", &uri, Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let decision = json!({ "first_id": a, "second_id": b, "decision": "same" });
    let status = library.status_of("PUT", NEAR, decision).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
