//! The model that learns the user's labels, against a real database.

use axum::http::StatusCode;
use serde_json::{json, Value};
use uuid::Uuid;

use readur::db::labels::LabelOrigin;
use readur::db::Database;
use readur::services::label_learning::worker::{learn_for, look};

#[path = "support/papers.rs"]
mod papers;
#[path = "support/photo_library.rs"]
mod photo_library;
use papers::{Dice, Made};
use photo_library::*;

const BILL: usize = 3;
const SCHOOL: usize = 9;

/// A made-up paper, stored with its text read.
async fn store(library: &Library, made: &Made) -> Uuid {
    let id = library.add(&made.name, made.text.as_bytes()).await;
    read(db(library), id, &made.text).await;
    id
}

async fn read(db: &Database, id: Uuid, text: &str) {
    sqlx::query("UPDATE documents SET ocr_text = $2, ocr_status = 'completed' WHERE id = $1")
        .bind(id)
        .bind(text)
        .execute(&db.pool)
        .await
        .unwrap();
    db.read_document_names(id, None).await.unwrap();
}

fn db(library: &Library) -> &Database {
    &library.ctx.state().db
}

async fn label(library: &Library, name: &str) -> Uuid {
    let label = library
        .ok("POST", "/api/labels", json!({ "name": name }))
        .await;
    text(&label["id"]).parse().unwrap()
}

async fn give(library: &Library, document: Uuid, label: Uuid) {
    let uri = format!("/api/labels/documents/{document}/labels/{label}");
    library.ok("POST", &uri, Value::Null).await;
}

async fn suggested(library: &Library, document: Uuid) -> Vec<Value> {
    let uri = format!("/api/labels/documents/{document}/suggestions");
    let found = library.get(&uri).await;
    found["suggestions"].as_array().unwrap().clone()
}

async fn origin(library: &Library, document: Uuid, label: Uuid) -> Option<String> {
    sqlx::query_scalar(
        "SELECT origin FROM document_labels WHERE document_id = $1 AND label_id = $2",
    )
    .bind(document)
    .bind(label)
    .fetch_optional(&db(library).pool)
    .await
    .unwrap()
}

/// A library with ten electricity bills and ten school papers, each with its label.
struct Labelled {
    library: Library,
    dice: Dice,
    bills: Uuid,
}

impl Labelled {
    async fn new() -> Self {
        let library = Library::new().await;
        let bills = label(&library, "Tiền điện").await;
        let school = label(&library, "Học hành").await;
        let mut dice = Dice::new(7);
        for n in 0..10 {
            for (kind, label) in [(BILL, bills), (SCHOOL, school)] {
                let mut made = papers::paper(&mut dice, kind);
                made.name = format!("scan {kind} {n}.pdf");
                let id = store(&library, &made).await;
                give(&library, id, label).await;
            }
        }
        Self {
            library,
            dice,
            bills,
        }
    }

    async fn learn(&self) {
        learn_for(db(&self.library), self.library.user)
            .await
            .unwrap();
    }

    async fn new_bill(&mut self) -> Uuid {
        let made = papers::paper(&mut self.dice, BILL);
        store(&self.library, &made).await
    }
}

#[tokio::test]
async fn labels_are_learned_suggested_and_decided_on() {
    let mut home = Labelled::new().await;
    let bill = home.new_bill().await;
    assert!(suggested(&home.library, bill).await.is_empty());
    home.learn().await;

    let status = home.library.get("/api/labels/learning").await;
    assert_eq!(
        (&status["mode"], &status["learning"]),
        (&json!("suggest"), &json!(false))
    );
    assert_eq!(status["labels"][0]["examples"], 10);
    assert_eq!(status["labels"][0]["trust"], "sure", "{status}");
    assert!(!status["trained_at"].is_null());

    let found = suggested(&home.library, bill).await;
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0]["name"], "Tiền điện");
    assert!(found[0]["given_by"].is_null());
    let because = found[0]["because"].as_array().unwrap();
    assert!((1..=4).contains(&because.len()), "{because:?}");

    // Suggesting changes nothing; accepting is giving the label.
    assert_eq!(origin(&home.library, bill, home.bills).await, None);
    give(&home.library, bill, home.bills).await;
    assert!(suggested(&home.library, bill).await.is_empty());

    let other = home.new_bill().await;
    let refuse = format!("/api/labels/documents/{other}/suggestions/{}", home.bills);
    let refused = home.library.status_of("DELETE", &refuse, Value::Null).await;
    assert_eq!(refused, StatusCode::NO_CONTENT);
    assert!(suggested(&home.library, other).await.is_empty());
    home.learn().await;
    assert!(suggested(&home.library, other).await.is_empty());
}

#[tokio::test]
async fn new_documents_are_labelled_only_when_asked_for() {
    let mut home = Labelled::new().await;
    home.learn().await;
    let before = home.new_bill().await;
    look(db(&home.library), false).await.unwrap();
    assert_eq!(origin(&home.library, before, home.bills).await, None);

    let apply = json!({ "mode": "apply" });
    home.library.ok("PUT", "/api/labels/learning", apply).await;
    let bill = home.new_bill().await;
    look(db(&home.library), false).await.unwrap();
    let given = origin(&home.library, bill, home.bills).await;
    assert_eq!(given.as_deref(), Some("model"));
    let found = suggested(&home.library, bill).await;
    assert_eq!(found[0]["given_by"], "model");
    assert!(!found[0]["because"].as_array().unwrap().is_empty());

    // Reading an old document again for the names in it is no reason to label it.
    let pool = &db(&home.library).pool;
    let again = "UPDATE document_readings SET due = 'read' WHERE document_id = $1";
    sqlx::query(again).bind(before).execute(pool).await.unwrap();
    let reread = db(&home.library).read_document_names(before, None).await;
    reread.unwrap();
    look(db(&home.library), false).await.unwrap();
    assert_eq!(origin(&home.library, before, home.bills).await, None);

    // Taken off, it stays off when the document is read again.
    let uri = format!("/api/labels/documents/{bill}/labels/{}", home.bills);
    let taken = home.library.status_of("DELETE", &uri, Value::Null).await;
    assert_eq!(taken, StatusCode::NO_CONTENT);
    let text = papers::paper(&mut home.dice, BILL).text;
    read(db(&home.library), bill, &text).await;
    look(db(&home.library), false).await.unwrap();
    assert_eq!(origin(&home.library, bill, home.bills).await, None);
}

#[tokio::test]
async fn only_what_the_user_said_is_learned_from() {
    let mut home = Labelled::new().await;
    let guess = label(&home.library, "Đoán").await;
    let mut guessed = Vec::new();
    for _ in 0..8 {
        let bill = home.new_bill().await;
        let given = db(&home.library)
            .add_labels_to_document(bill, &[guess], home.library.user, LabelOrigin::Ai)
            .await;
        given.unwrap();
        guessed.push(bill);
    }
    home.learn().await;
    let named = |status: &Value| {
        let labels = status["labels"].as_array().unwrap().clone();
        labels.into_iter().find(|l| l["name"] == "Đoán")
    };
    assert!(named(&home.library.get("/api/labels/learning").await).is_none());

    // Keeping the set as it is says nothing of each label; giving it again does.
    let uri = format!("/api/labels/documents/{}", guessed[0]);
    let kept = json!({ "label_ids": [guess, home.bills] });
    home.library.ok("PUT", &uri, kept).await;
    let kept = origin(&home.library, guessed[0], guess).await;
    assert_eq!(kept.as_deref(), Some("ai"));
    let all = json!({ "document_ids": guessed, "label_ids": [guess], "mode": "add" });
    home.library
        .ok("POST", "/api/labels/bulk/documents", all)
        .await;
    let confirmed = origin(&home.library, guessed[0], guess).await;
    assert_eq!(confirmed.as_deref(), Some("user"));
    home.learn().await;
    let status = home.library.get("/api/labels/learning").await;
    assert_eq!(named(&status).unwrap()["examples"], 8);
}

#[tokio::test]
async fn what_an_assistant_takes_off_is_not_learned_from() {
    let mut home = Labelled::new().await;
    let bill = home.new_bill().await;
    let (db, user) = (db(&home.library), home.library.user);
    let bills = [home.bills];
    let given = db.add_labels_to_document(bill, &bills, user, LabelOrigin::Ai);
    given.await.unwrap();
    let taken = db.remove_document_label_for_user(bill, home.bills, user, LabelOrigin::Ai);
    taken.await.unwrap();
    let library = db.label_library(user, 100).await.unwrap();
    assert!(library.lessons.iter().all(|l| l.refused.is_empty()));
    home.learn().await;
    assert!(suggested(&home.library, bill).await.is_empty());

    // The user's no outlasts a machine that puts the label back.
    let refuse = format!("/api/labels/documents/{bill}/suggestions/{}", home.bills);
    home.library.ok("DELETE", &refuse, Value::Null).await;
    let given = db.add_labels_to_document(bill, &bills, user, LabelOrigin::Ai);
    given.await.unwrap();
    let library = db.label_library(user, 100).await.unwrap();
    assert_eq!(
        library
            .lessons
            .iter()
            .map(|l| l.refused.len())
            .sum::<usize>(),
        1
    );
}

#[tokio::test]
async fn a_user_who_took_every_label_off_is_learned_from_anew() {
    let home = Labelled::new().await;
    home.learn().await;
    let db = db(&home.library);
    for sql in [
        "DELETE FROM document_labels",
        "UPDATE label_learning SET trained_at = NOW() - INTERVAL '1 day'",
    ] {
        sqlx::query(sql).execute(&db.pool).await.unwrap();
    }
    assert_eq!(db.due_label_learning().await.unwrap(), [home.library.user]);
    home.learn().await;
    assert!(db.due_label_learning().await.unwrap().is_empty());
}

#[tokio::test]
async fn it_learns_again_when_enough_changed() {
    let home = Labelled::new().await;
    let db = db(&home.library);
    let user = home.library.user;
    // Not while the user is still at it.
    assert!(db.due_label_learning().await.unwrap().is_empty());
    let later = "UPDATE document_labels SET created_at = created_at - INTERVAL '5 minutes'";
    sqlx::query(later).execute(&db.pool).await.unwrap();
    assert_eq!(db.due_label_learning().await.unwrap(), [user]);
    home.learn().await;
    let later = "UPDATE label_learning SET trained_at = NOW() - INTERVAL '3 minutes'";
    sqlx::query(later).execute(&db.pool).await.unwrap();
    assert!(db.due_label_learning().await.unwrap().is_empty());

    let again = home
        .library
        .ok("POST", "/api/labels/learning/train", Value::Null)
        .await;
    assert_eq!(again["learning"], true);
    look(db, false).await.unwrap();
    let status = home.library.get("/api/labels/learning").await;
    assert_eq!(status["learning"], false);

    let off = json!({ "mode": "off" });
    home.library.ok("PUT", "/api/labels/learning", off).await;
    let refused = home
        .library
        .status_of("POST", "/api/labels/learning/train", Value::Null)
        .await;
    assert_eq!(refused, StatusCode::CONFLICT);
}

#[tokio::test]
async fn nobody_else_sees_or_changes_anything() {
    let mut home = Labelled::new().await;
    home.learn().await;
    let bill = home.new_bill().await;
    let auth = home.library.ctx.auth_helper();
    let other = auth.create_test_user().await;
    let own = home.library.token.clone();
    home.library.token = auth.login_user(&other.username, &other.password).await;

    let status = home.library.get("/api/labels/learning").await;
    assert!(status["labels"].as_array().unwrap().is_empty() && status["trained_at"].is_null());
    for (method, uri) in [
        ("GET", format!("/api/labels/documents/{bill}/suggestions")),
        (
            "DELETE",
            format!("/api/labels/documents/{bill}/suggestions/{}", home.bills),
        ),
    ] {
        let status = home.library.status_of(method, &uri, Value::Null).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}");
    }
    home.library.token = own;
    assert_eq!(suggested(&home.library, bill).await.len(), 1);
}
