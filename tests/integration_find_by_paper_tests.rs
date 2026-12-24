//! Finding documents by what they say of themselves: kind, issuer, signer, number and date, and
//! by their name.

use axum::http::StatusCode;
use serde_json::{json, Value};
use uuid::Uuid;

#[path = "support/photo_library.rs"]
mod photo_library;
use photo_library::*;

struct Paper<'a> {
    file: &'a str,
    text: &'a str,
    details: Value,
}

async fn add(library: &Library, paper: Paper<'_>) -> Uuid {
    let id = library.add(paper.file, paper.text.as_bytes()).await;
    let uri = format!("/api/knowledge/documents/{id}");
    library.ok("PATCH", &uri, paper.details).await;
    sqlx::query("UPDATE documents SET ocr_text = $2 WHERE id = $1")
        .bind(id)
        .bind(paper.text)
        .execute(&library.ctx.state().db.pool)
        .await
        .unwrap();
    id
}

/// A decision, a circular and an invoice.
async fn three_papers(library: &Library) -> [Uuid; 3] {
    let decision = add(
        library,
        Paper {
            file: "219910.txt",
            text: "ban hành kế hoạch",
            details: json!({
                "document_type": "Quyết định", "document_number": "1953/QĐ-TTg",
                "correspondent": "Thủ tướng Chính phủ", "signer": "Nguyễn Văn Hùng",
                "document_date": "2026-10-08",
            }),
        },
    );
    let circular = add(
        library,
        Paper {
            file: "Thông tư_phân-cấp.txt",
            text: "phân cấp quản lý cán bộ",
            details: json!({
                "document_type": "Thông tư", "document_number": "22/2026/TT-BVHTTDL",
                "correspondent": "Bộ Văn hóa, Thể thao và Du lịch", "signer": "Nguyễn Văn Hưng",
                "document_date": "2026-07-31",
            }),
        },
    );
    let invoice = add(
        library,
        Paper {
            file: "dien thang 9.txt",
            text: "tiền điện",
            details: json!({ "document_type": "quyết định", "correspondent": "EVN" }),
        },
    );
    [decision.await, circular.await, invoice.await]
}

fn query(pairs: &[(&str, &str)]) -> String {
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    query.extend_pairs(pairs);
    query.finish()
}

/// The ids found, the same way by the list and by both searches.
async fn found(library: &Library, pairs: &[(&str, &str)]) -> Vec<Uuid> {
    let mut answers = Vec::new();
    for path in ["documents", "search", "search/enhanced"] {
        let answer = library.get(&format!("/api/{path}?{}", query(pairs))).await;
        let mut ids: Vec<Uuid> = answer["documents"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d["id"].as_str().unwrap().parse().unwrap())
            .collect();
        let total = answer["total"]
            .as_u64()
            .or_else(|| answer["pagination"]["total"].as_u64());
        assert_eq!(total, Some(ids.len() as u64), "{path}");
        ids.sort();
        answers.push(ids);
    }
    assert!(
        answers.iter().all(|a| *a == answers[0]),
        "{pairs:?}: {answers:?}"
    );
    answers.remove(0)
}

fn sorted(ids: &[Uuid]) -> Vec<Uuid> {
    let mut ids = ids.to_vec();
    ids.sort();
    ids
}

#[tokio::test]
async fn documents_are_found_by_what_they_are() {
    let library = Library::new().await;
    let [decision, circular, invoice] = three_papers(&library).await;
    for (pairs, expected) in [
        // Capitals never count; accents only when some are typed.
        (
            vec![("document_types", "Quyết định")],
            vec![decision, invoice],
        ),
        (
            vec![("document_types", "quyet dinh")],
            vec![decision, invoice],
        ),
        (
            vec![("document_types", "Quyết định|Thông tư")],
            vec![decision, circular, invoice],
        ),
        (vec![("signers", "Nguyễn Văn Hùng")], vec![decision]),
        (
            vec![("signers", "nguyen van hung")],
            vec![decision, circular],
        ),
        (vec![("signers", "Hùng")], vec![]),
        // A name with commas is one name.
        (
            vec![("correspondents", "Bộ Văn hóa, Thể thao và Du lịch")],
            vec![circular],
        ),
        // A number however it is written, or a part of it.
        (vec![("document_number", "1953/QĐ-TTg")], vec![decision]),
        (vec![("document_number", "1953 qd ttg")], vec![decision]),
        (vec![("document_number", "1953")], vec![decision]),
        (vec![("document_number", "1954")], vec![]),
        // The day on the paper, both ends included.
        (vec![("dated_from", "2026-07-31")], vec![decision, circular]),
        (vec![("dated_from", "2026-08-01")], vec![decision]),
        (vec![("dated_to", "2026-07-31")], vec![circular]),
        (
            vec![
                ("document_types", "Quyết định"),
                ("dated_from", "2026-01-01"),
            ],
            vec![decision],
        ),
        (vec![("name", "phan CAP")], vec![circular]),
        (vec![("name", "cấp thông")], vec![circular]),
        (vec![("name", "%")], vec![]),
    ] {
        if pairs == [("name", "%")] {
            let uri = format!("/api/documents?{}", query(&pairs));
            assert_eq!(
                library.status_of("GET", &uri, Value::Null).await,
                StatusCode::BAD_REQUEST
            );
            continue;
        }
        assert_eq!(
            found(&library, &pairs).await,
            sorted(&expected),
            "{pairs:?}"
        );
    }
}

#[tokio::test]
async fn a_search_looks_at_names_too() {
    let library = Library::new().await;
    let [decision, circular, _] = three_papers(&library).await;
    let search = |text: &'static str, mode: &'static str| {
        let library = &library;
        async move {
            let uri = query(&[("query", text), ("search_mode", mode)]);
            let answer = library.get(&format!("/api/search/enhanced?{uri}")).await;
            let docs = answer["documents"].as_array().unwrap().clone();
            docs.iter().map(|d| text_id(&d["id"])).collect::<Vec<_>>()
        }
    };
    assert_eq!(search("219910", "simple").await, [decision]);
    // One word from the name, one from the text.
    assert_eq!(search("thong tu can bo", "simple").await, [circular]);
    assert_eq!(search("thông tư phân cấp", "phrase").await, [circular]);
    assert_eq!(search("\"thong tu\" -ke", "boolean").await, [circular]);
    // The ending of a file name is no word of it.
    assert!(search("txt", "simple").await.is_empty());
    // A new name is found at once, the old one no more.
    let uri = format!("/api/knowledge/documents/{decision}");
    let renamed = json!({ "name": "Kế hoạch thi hành Luật Xuất bản" });
    library.ok("PATCH", &uri, renamed).await;
    assert_eq!(search("luat xuat ban", "simple").await, [decision]);
    assert!(search("219910", "simple").await.is_empty());
}

fn text_id(value: &Value) -> Uuid {
    value.as_str().unwrap().parse().unwrap()
}

#[tokio::test]
async fn what_can_be_picked_is_listed_with_how_many() {
    let library = Library::new().await;
    three_papers(&library).await;
    let facets = library.get("/api/search/facets").await;
    let kinds = facets["document_types"].as_array().unwrap();
    let kinds: Vec<_> = kinds
        .iter()
        .map(|k| (text(&k["value"]).to_lowercase(), k["count"].as_i64()))
        .collect();
    assert_eq!(
        kinds,
        [("quyết định".into(), Some(2)), ("thông tư".into(), Some(1))]
    );
    assert_eq!(facets["correspondents"].as_array().unwrap().len(), 3);
    // Two people whose names differ by an accent stay two.
    assert_eq!(facets["signers"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn documents_are_sorted_by_the_day_they_carry() {
    let library = Library::new().await;
    let [decision, circular, invoice] = three_papers(&library).await;
    for (order, expected) in [
        ("desc", [decision, circular, invoice]),
        ("asc", [circular, decision, invoice]),
    ] {
        let uri = format!("/api/documents?sort_by=document_date&sort_order={order}");
        let answer = library.get(&uri).await;
        let ids: Vec<Uuid> = answer["documents"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| text_id(&d["id"]))
            .collect();
        // One without a day comes last either way.
        assert_eq!(ids, expected, "{order}");
    }
}

#[tokio::test]
async fn nonsense_is_refused() {
    let library = Library::new().await;
    for pairs in [
        [("dated_from", "31/07/2026")],
        [("document_number", "//")],
        [("name", "  ")],
    ] {
        let uri = format!("/api/documents?{}", query(&pairs));
        let status = library.status_of("GET", &uri, Value::Null).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{pairs:?}");
    }
    let uri = "/api/documents?dated_from=2026-02-01&dated_to=2026-01-01";
    assert_eq!(
        library.status_of("GET", uri, Value::Null).await,
        StatusCode::BAD_REQUEST
    );
}
