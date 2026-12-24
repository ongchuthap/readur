//! Names read from documents, who they are, and who has to do with whom.

use axum::http::StatusCode;
use serde_json::{json, Value};
use tower::util::ServiceExt;
use uuid::Uuid;
use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use readur::knowledge::worker as analysis;
use readur::services::linking::worker;
use readur::test_utils::{document_helpers, TestContext};

struct Session<'a> {
    ctx: &'a TestContext,
    user: Uuid,
    token: String,
}

impl<'a> Session<'a> {
    async fn new(ctx: &'a TestContext) -> Self {
        let auth = ctx.auth_helper();
        let admin = auth.create_admin_user().await;
        let token = auth.login_user(&admin.username, &admin.password).await;
        Self {
            ctx,
            user: admin.user_response.id,
            token,
        }
    }

    async fn call(&self, method: &str, uri: &str, body: Value) -> (StatusCode, Value) {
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
    async fn ok(&self, method: &str, uri: &str, body: Value) -> Value {
        let (status, answer) = self.call(method, uri, body).await;
        assert!(status.is_success(), "{method} {uri}: {status} {answer}");
        answer
    }

    async fn get(&self, uri: &str) -> Value {
        self.ok("GET", uri, Value::Null).await
    }

    async fn party(&self, kind: &str, name: &str, facts: Value) -> String {
        let body = json!({ "kind": kind, "name": name, "facts": facts });
        let made = self.ok("POST", "/api/parties", body).await;
        made["id"].as_str().unwrap().to_string()
    }

    /// Puts a document in the archive whose text is still to be read.
    async fn arrives(&self, name: &str, text: &str) -> Uuid {
        let mut doc = document_helpers::create_test_document(self.user);
        doc.file_hash = Some(Uuid::new_v4().simple().to_string());
        doc.original_filename = name.into();
        doc.content = None;
        doc.ocr_text = Some(text.into());
        self.ctx.state().db.create_document(doc).await.unwrap().id
    }

    async fn document(&self, name: &str, text: &str) -> Uuid {
        let id = self.arrives(name, text).await;
        let db = &self.ctx.state().db;
        db.read_document_names(id, None).await.unwrap();
        id
    }

    /// Lets the background catch up.
    async fn settle_down(&self) {
        while worker::look(&self.ctx.state().db).await.unwrap().is_some() {}
    }

    async fn around(&self, id: &str, query: &str) -> Value {
        self.get(&format!("/api/parties/{id}/around?{query}")).await
    }

    /// The names found in a document: `(name, record, decided by)`.
    async fn names_in(&self, document: Uuid) -> Vec<(String, Value, Value)> {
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

    async fn total(&self) -> i64 {
        self.get("/api/parties").await["total"].as_i64().unwrap()
    }

    async fn settle(&self, kind: &str, name: &str, action: &str, party: Option<&str>) -> Value {
        let body = json!({ "kind": kind, "name": name, "action": action, "party_id": party });
        self.ok("POST", "/api/parties/mentions", body).await
    }
}

/// The names of a list of neighbours, or of names in a text.
fn names(list: &Value) -> Vec<&str> {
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

/// A model that answers `entities` about a text holding `marker`.
async fn model(server: &MockServer, marker: &'static str, entities: Value) {
    let first = json!({ "title": "Giấy tờ", "summary": "Tóm tắt.", "entities": entities });
    for (question, answer) in [
        ("You file documents", first),
        ("You read one document", json!({ "facts": [] })),
    ] {
        let answer = json!({ "choices": [{ "message": { "content": answer.to_string() } }] });
        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .and(body_string_contains(marker))
            .and(body_string_contains(question))
            .respond_with(ResponseTemplate::new(200).set_body_json(answer))
            .mount(server)
            .await;
    }
}

const MARRIAGE: &str = "GIẤY CHỨNG NHẬN KẾT HÔN\nSố: 45/2012\nHọ và tên vợ: Trần Thị Bích\n\
    Ngày sinh: 12/3/1985\nHọ và tên chồng: Nguyễn Văn An\nNgày sinh: 05/11/1983\n\
    Ngày 02 tháng 9 năm 2012";
const CONTRACT: &str = "HỢP ĐỒNG LAO ĐỘNG\nSố: 12/2019/HĐLĐ\nNgày 04 tháng 5 năm 2019\n\
    BÊN A: CÔNG TY CỔ PHẦN HOÀ PHÁT LONG\nMã số thuế: 0100109106\n\
    Đại diện: Ông Vũ Đức Long, chức vụ: Giám đốc\n\
    BÊN B: Ông Nguyễn Văn An\nNgày sinh: 05/11/1983\nĐiện thoại: 0912 345 678\n";

#[tokio::test]
async fn names_are_read_without_a_model_and_stay_off_the_lists() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let contract = me.document("hdld.pdf", CONTRACT).await;

    let found = me
        .get(&format!("/api/parties/documents/{contract}/names"))
        .await;
    assert_eq!(
        names(&found["names"]),
        [
            "Công ty Cổ phần Hoà Phát Long",
            "Vũ Đức Long",
            "Nguyễn Văn An"
        ],
        "{found}"
    );
    let units: Vec<u16> = CONTRACT.encode_utf16().collect();
    let span = &found["names"][2]["spans"][0];
    let (start, end) = (
        span["start"].as_u64().unwrap() as usize,
        span["end"].as_u64().unwrap() as usize,
    );
    assert_eq!(
        String::from_utf16_lossy(&units[start..end]),
        "Nguyễn Văn An"
    );
    assert_eq!(found["names"][2]["party"], Value::Null);
    let an = found["names"][2]["tentative_id"]
        .as_str()
        .unwrap()
        .to_string();

    // On no list, in no search, count, export or question of the address book.
    assert_eq!(me.total().await, 0);
    assert_eq!(me.get("/api/parties?query=nguyen").await["total"], 0);
    let parties = me.get(&format!("/api/parties/documents/{contract}")).await;
    assert_eq!(parties["parties"], json!([]));
    let (_, file) = me
        .call("GET", "/api/parties/export?format=csv", Value::Null)
        .await;
    assert!(!file.to_string().contains("Long"), "{file}");
    let review = me.get("/api/parties/review").await;
    assert_eq!(review["duplicates"], json!([]));
    assert_eq!(review["mention_total"], 0, "one paper is no question yet");
    assert_eq!(review["proposals"], json!([]));
    for uri in [
        format!("/api/parties/{an}"),
        format!("/api/parties/{an}/documents"),
    ] {
        assert_eq!(
            me.call("GET", &uri, Value::Null).await.0,
            StatusCode::NOT_FOUND
        );
    }
    let (status, _) = me
        .call("DELETE", &format!("/api/parties/{an}"), Value::Null)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Where they are asked for they are there, marked as tentative.
    let around = me.around(&an, "").await;
    assert_eq!(around["center"]["tentative"], true);
    assert_eq!(
        names(&around["nodes"]),
        ["Công ty Cổ phần Hoà Phát Long"],
        "{around}"
    );
    assert_eq!(around["nodes"][0]["kind"], "proposed");
}

#[tokio::test]
async fn analysis_and_rules_keep_what_they_found() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let db = &ctx.state().db;
    let paper = me.document("hdld.pdf", CONTRACT).await;
    let sources = || async {
        sqlx::query_as::<_, (String, bool, bool)>(
            "SELECT name, found ? 'ai', found ? 'rule' FROM document_entities
             WHERE document_id = $1 AND kind = 'person' ORDER BY norm",
        )
        .bind(paper)
        .fetch_all(&db.pool)
        .await
        .unwrap()
    };
    let person =
        |name: &str| json!({ "kind": "person", "name": name, "role": "buyer", "number": "" });
    let server = MockServer::start().await;
    let entities = json!([person("Nguyễn Văn An"), person("Hồ Lan")]);
    model(&server, "HOÀ PHÁT LONG", entities).await;
    let provider = json!({ "name": "Test", "kind": "openai_compatible", "model": "small",
                           "is_active": true, "base_url": format!("{}/v1", server.uri()) });
    me.ok("POST", "/api/knowledge/providers", provider).await;
    db.enqueue_analysis_after_ocr(paper).await.unwrap();
    analysis::drain_once(db).await.unwrap();
    let both = |name: &str, ai, rule| (name.to_string(), ai, rule);
    let all = [
        both("Hồ Lan", true, false),
        both("Nguyễn Văn An", true, true),
        both("Vũ Đức Long", false, true),
    ];
    assert_eq!(sources().await, all);

    // Reading again keeps what analysis found, and analysis what was read.
    db.read_document_names(paper, None).await.unwrap();
    assert_eq!(sources().await, all);
    server.reset().await;
    model(&server, "HOÀ PHÁT LONG", json!([])).await;
    db.enqueue_analysis_after_ocr(paper).await.unwrap();
    analysis::drain_once(db).await.unwrap();
    let left = [
        both("Nguyễn Văn An", false, true),
        both("Vũ Đức Long", false, true),
    ];
    assert_eq!(sources().await, left);
}

#[tokio::test]
async fn one_decision_holds_for_the_whole_archive() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let mut papers = Vec::new();
    for i in 0..3 {
        let text = format!(
            "GIẤY ĐỀ NGHỊ SỐ {i}\nHọ và tên: Đỗ Thị Hà\nNgười nhận: Ông Ngô Văn Kiên\nĐơn vị: Công ty TNHH Sao Mai"
        );
        papers.push(me.document(&format!("don{i}.pdf"), &text).await);
    }
    let review = me.get("/api/parties/review").await;
    assert_eq!(review["mention_total"], 3, "{review}");
    let ha = review["mentions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["name"] == "Đỗ Thị Hà")
        .unwrap();
    assert_eq!(ha["document_count"], 3);

    // Confirmed: the record the diagram showed is now one like any other.
    let made = me.settle("person", "Đỗ Thị Hà", "create", None).await;
    assert_eq!(made["id"], ha["party_id"]);
    assert_eq!(made["document_count"], 3);
    assert_eq!(me.total().await, 1);

    // "This is that record": it joins it, and can be taken apart again.
    let kien = me.party("person", "Ngô Trung Kiên", json!([])).await;
    let linked = me
        .settle("person", "Ngô Văn Kiên", "link", Some(&kien))
        .await;
    assert_eq!(linked["id"], json!(kien));
    assert_eq!(linked["document_count"], 3);
    assert_eq!(linked["merged"][0]["name"], "Ngô Văn Kiên");

    // "Not a name": gone, and not found again.
    me.settle("organization", "Công ty TNHH Sao Mai", "ignore", None)
        .await;
    me.settle_down().await;
    let db = &ctx.state().db;
    db.read_document_names(papers[0], None).await.unwrap();
    assert_eq!(
        names_of(&me.names_in(papers[0]).await),
        ["Đỗ Thị Hà", "Ngô Văn Kiên"]
    );
    assert_eq!(me.get("/api/parties/review").await["mention_total"], 0);

    // Later papers follow.
    let later = me
        .document(
            "don9.pdf",
            "Người nhận: Ông Ngô Văn Kiên\nHọ và tên: Đỗ Thị Hà",
        )
        .await;
    let found = me.names_in(later).await;
    assert_eq!(found[0].1, json!(kien));
    assert_eq!(found[0].2, "decided");
    assert_eq!(found[1].1, made["id"]);
}

fn names_of(found: &[(String, Value, Value)]) -> Vec<&str> {
    found.iter().map(|f| f.0.as_str()).collect()
}

#[tokio::test]
async fn a_record_is_linked_by_itself_only_with_more_than_a_name() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let born = |date: &str, phone: &str| json!([{ "field": "birth.date", "value": date }, { "field": "phone", "value": phone }]);
    let elder = me
        .party(
            "person",
            "Nguyễn Văn Hùng",
            born("05/06/1960", "0912 000 001"),
        )
        .await;
    let younger = me
        .party(
            "person",
            "Nguyễn Văn Hùng",
            born("17/08/1988", "0912 000 002"),
        )
        .await;

    // The name alone: ask, and say who it could be.
    let bare = me
        .document("a.pdf", "Người nhận: Ông Nguyễn Văn Hùng")
        .await;
    let found = me
        .get(&format!("/api/parties/documents/{bare}/names"))
        .await;
    let name = &found["names"][0];
    assert_eq!(name["party"], Value::Null, "{found}");
    assert_eq!(name["likely"].as_array().unwrap().len(), 2, "{found}");

    // A date of birth tells the two apart, and what was compared can be read.
    let dated = "ĐƠN ĐỀ NGHỊ\nHọ và tên: Nguyễn Văn Hùng\nNgày sinh: 17/08/1988";
    let paper = me.document("b.pdf", dated).await;
    let found = me
        .get(&format!("/api/parties/documents/{paper}/names"))
        .await;
    let name = &found["names"][0];
    assert_eq!(name["party"]["id"], json!(younger), "{found}");
    assert_eq!(name["settled_by"], "likely");
    let first = &name["likely"][0];
    assert!(first["probability"].as_f64().unwrap() > 0.99, "{first}");
    let clues: Vec<&str> = first["reasons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["clue"].as_str().unwrap())
        .collect();
    assert_eq!(clues, ["name", "birth_date"]);

    // A phone number leads to the record that holds it.
    let call = me.document("c.pdf", "Gọi anh Hùng: 0912.000.001").await;
    let parties = me.get(&format!("/api/parties/documents/{call}")).await;
    assert_eq!(
        parties["parties"][0]["party"]["id"],
        json!(elder),
        "{parties}"
    );

    // Another ID number: somebody else, whatever else agrees.
    me.ok(
        "POST",
        &format!("/api/parties/{younger}/facts"),
        json!({ "field": "id.national", "value": "001088000127" }),
    )
    .await;
    let other = format!("{dated}\nSố CCCD: 001088000999");
    let other = me.document("d.pdf", &other).await;
    let found = me.names_in(other).await;
    assert_eq!(found[0].1, Value::Null, "{found:?}");

    // Both of one name in one paper: neither is guessed.
    let both =
        "Bên bán: Ông Nguyễn Văn Hùng, sinh năm 1960\nBên mua: Ông Nguyễn Văn Hùng, sinh năm 1988";
    let both = me.document("e.pdf", both).await;
    assert_eq!(me.names_in(both).await[0].1, Value::Null);
}

#[tokio::test]
async fn relations_are_proposed_with_their_quote_until_decided() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let paper = me.document("ket-hon.pdf", MARRIAGE).await;
    let names = me
        .get(&format!("/api/parties/documents/{paper}/names"))
        .await;
    let id = |name: &str| {
        let all = names["names"].as_array().unwrap();
        let one = all.iter().find(|n| n["name"] == name).unwrap();
        one["tentative_id"].as_str().unwrap().to_string()
    };
    let (an, bich) = (id("Nguyễn Văn An"), id("Trần Thị Bích"));

    let evidence = me
        .get(&format!("/api/parties/evidence?a={an}&b={bich}"))
        .await;
    let fact = &evidence["facts"][0];
    assert_eq!(
        (&fact["field"], &fact["kind"]),
        (&json!("rel.spouse"), &json!("proposed"))
    );
    assert_eq!(fact["origin"], "rule");
    assert_eq!(fact["document"]["id"], json!(paper));
    let quote = fact["quote"].as_str().unwrap();
    let on_one_line = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(quote.contains("Nguyễn Văn An"), "{quote}");
    let units: Vec<u16> = MARRIAGE.encode_utf16().collect();
    let (from, to) = (
        fact["quote_start"].as_u64().unwrap(),
        fact["quote_end"].as_u64().unwrap(),
    );
    assert_eq!(
        on_one_line(&String::from_utf16_lossy(
            &units[from as usize..to as usize]
        )),
        quote
    );

    // It waits for the name: the address book asks for the one first.
    me.settle("person", "Nguyễn Văn An", "create", None).await;
    let review = me.get("/api/parties/review").await;
    let proposal = &review["proposals"][0];
    assert_eq!(proposal["field"], "rel.spouse", "{review}");
    assert_eq!(review["proposals"].as_array().unwrap().len(), 1);

    // Accepted, the other one becomes a record as well.
    let body = json!({ "fact_ids": [proposal["id"]], "accept": true });
    me.ok("POST", "/api/parties/facts/decide", body).await;
    let wife = me.get(&format!("/api/parties/{bich}")).await;
    assert_eq!(wife["name"], "Trần Thị Bích");
    let tree = me.get(&format!("/api/parties/{an}/family")).await;
    assert_eq!(tree["couples"][0]["kind"], "stated", "{tree}");
    let around = me.around(&bich, "").await;
    assert_eq!(around["nodes"][0]["group"], "family");
    assert_eq!(around["nodes"][0]["kind"], "stated");

    // Read again, it is not proposed a second time.
    let db = &ctx.state().db;
    db.read_document_names(paper, None).await.unwrap();
    assert_eq!(me.get("/api/parties/review").await["proposals"], json!([]));
}

#[tokio::test]
async fn a_rule_is_trusted_or_switched_off_by_what_is_decided() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let db = &ctx.state().db;
    let paper = |i: usize| {
        let wife = ["Bích", "Cúc", "Dung", "Hoa", "Lan", "Mai", "Nga"][i % 7];
        let middle = ["Thị", "Thu", "Ngọc", "Thanh", "Kim", "Mỹ"][i / 7];
        format!(
            "GIẤY CHỨNG NHẬN KẾT HÔN\nHọ và tên vợ: Trần {middle} {wife}\nHọ và tên chồng: Lê {middle} Sơn"
        )
    };
    let decide = |paper: Uuid, accept: bool| {
        let me = &me;
        async move {
            let ids: Vec<Uuid> = sqlx::query_scalar(
                "SELECT id FROM party_facts WHERE document_id = $1 AND status = 'proposed'",
            )
            .bind(paper)
            .fetch_all(&me.ctx.state().db.pool)
            .await
            .unwrap();
            assert_eq!(ids.len(), 1);
            let body = json!({ "fact_ids": ids, "accept": accept });
            me.ok("POST", "/api/parties/facts/decide", body).await;
        }
    };
    let kind_in = |paper: Uuid| {
        let me = &me;
        async move {
            let around = me
                .get(&format!("/api/parties/documents/{paper}/around"))
                .await;
            around["links"][0]["kind"].clone()
        }
    };
    // 35 right and none wrong: the lower bound passes 0.90.
    for i in 0..34 {
        let paper = me.document(&format!("{i}.pdf"), &paper(i)).await;
        decide(paper, true).await;
    }
    let next = me.document("next.pdf", &paper(40)).await;
    assert_eq!(kind_in(next).await, "proposed");
    decide(next, true).await;
    let trusted = me.document("trusted.pdf", &paper(41)).await;
    assert_eq!(kind_in(trusted).await, "stated");
    let review = me.get("/api/parties/review").await;
    assert_eq!(
        review["proposals"],
        json!([]),
        "a trusted rule asks nothing"
    );

    // More wrong than right: it says nothing more, and what it said last is gone.
    sqlx::query(
        "UPDATE party_facts SET status = 'rejected' WHERE id IN
           (SELECT id FROM party_facts WHERE rule_key IS NOT NULL AND status = 'accepted' LIMIT 20)",
    )
    .execute(&db.pool)
    .await
    .unwrap();
    decide(trusted, false).await;
    let off = me.document("off.pdf", &paper(39)).await;
    let left: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM party_facts WHERE status = 'proposed'")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(left, 0);
    assert_ne!(kind_in(off).await, "stated");
}

#[tokio::test]
async fn documents_from_before_are_read_in_the_background() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let db = &ctx.state().db;
    let mut papers = Vec::new();
    for i in 0..25 {
        let text = format!("Biên nhận số {i}\nNgười nhận: Bà Lý Thu Thảo\nghi chú: bé Tôm Hùm Đất");
        papers.push(me.arrives(&format!("bn{i}.pdf"), &text).await);
    }
    let state = me.get("/api/parties/linking").await;
    assert_eq!(state, json!({ "enabled": true, "pending": 25 }));
    // One batch, then the server goes down: the rest is still to do.
    worker::look(db).await.unwrap();
    let state = me.get("/api/parties/linking").await;
    assert_eq!(state["pending"], 5);
    me.settle_down().await;
    assert_eq!(me.get("/api/parties/linking").await["pending"], 0);
    let review = me.get("/api/parties/review").await;
    assert_eq!(review["mentions"][0]["document_count"], 25, "{review}");

    // A name no rule can read is found once somebody goes by it.
    let nick = me
        .party(
            "person",
            "Lý Gia Bảo",
            json!([{ "field": "name.alias", "value": "Tôm Hùm Đất" }]),
        )
        .await;
    me.settle_down().await;
    let record = me.get(&format!("/api/parties/{nick}")).await;
    let found = me.names_in(papers[24]).await;
    assert!(
        names_of(&found).contains(&"Tôm Hùm Đất"),
        "{record} {found:?}"
    );

    // New text, new names.
    sqlx::query("UPDATE documents SET ocr_text = 'Người nhận: Ông Phan Bá Vành' WHERE id = $1")
        .bind(papers[0])
        .execute(&db.pool)
        .await
        .unwrap();
    me.settle_down().await;
    assert_eq!(names_of(&me.names_in(papers[0]).await), ["Phan Bá Vành"]);
}

#[tokio::test]
async fn linking_can_be_switched_off_and_on() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let kept = me.document("a.pdf", MARRIAGE).await;
    me.settle("person", "Trần Thị Bích", "create", None).await;
    let state = me
        .ok("PUT", "/api/parties/linking", json!({ "enabled": false }))
        .await;
    assert_eq!(state["enabled"], false);
    me.settle_down().await;
    let state = me.get("/api/parties/linking").await;
    assert_eq!(state, json!({ "enabled": false, "pending": 0 }));
    let found = me.names_in(kept).await;
    assert_eq!(
        names_of(&found),
        ["Trần Thị Bích"],
        "what was confirmed stays"
    );
    let later = me.document("b.pdf", CONTRACT).await;
    me.settle_down().await;
    assert_eq!(me.names_in(later).await.len(), 0);
    assert_eq!(me.get("/api/parties/review").await["mention_total"], 0);

    me.ok("PUT", "/api/parties/linking", json!({ "enabled": true }))
        .await;
    me.settle_down().await;
    assert_eq!(me.names_in(later).await.len(), 3);
}

#[tokio::test]
async fn the_diagram_keeps_secrets_from_both_ends() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let parish = me
        .party("organization", "Giáo xứ Thạch Bích", json!([]))
        .await;
    let friend = me.party("person", "Đinh Công Tráng", json!([])).await;
    let an = me
        .party(
            "person",
            "Nguyễn Văn An",
            json!([
                { "field": "congregation", "related_party_id": parish },
                { "field": "rel.friend", "related_party_id": friend },
            ]),
        )
        .await;
    for (center, other) in [(&an, 1), (&parish, 0)] {
        let around = me.around(center, "").await;
        assert_eq!(around["nodes"].as_array().unwrap().len(), other, "{around}");
        assert_eq!(around["secret"], 1, "{around}");
        let around = me.around(center, "reveal=true").await;
        assert_eq!(around["nodes"].as_array().unwrap().len(), other + 1);
    }
    let uri = format!("/api/parties/evidence?a={parish}&b={an}");
    let hidden = me.get(&uri).await;
    assert_eq!(
        (&hidden["facts"], &hidden["secret"]),
        (&json!([]), &json!(1))
    );
    let open = me.get(&format!("{uri}&reveal=true")).await;
    assert_eq!(open["facts"][0]["field"], "congregation");
    let way = format!("/api/parties/connection?from={parish}&to={friend}");
    assert_eq!(me.get(&way).await["ways"], json!([]));
    let open = me.get(&format!("{way}&reveal=true")).await;
    assert_eq!(open["ways"][0]["steps"].as_array().unwrap().len(), 3);
    let groups = me.get("/api/parties/clusters").await;
    assert!(!groups["node_links"].to_string().contains("congregation"));
}

#[tokio::test]
async fn my_own_record_is_no_bridge_between_others() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let wife = me.party("person", "Trần Thị Bích", json!([])).await;
    let firm = me
        .party("organization", "Công ty Hoà Phát Long", json!([]))
        .await;
    let own = me
        .party(
            "person",
            "Nguyễn Văn An",
            json!([
                { "field": "rel.spouse", "related_party_id": wife },
                { "field": "employment.org", "related_party_id": firm, "note": "Kỹ sư" },
            ]),
        )
        .await;
    let way = format!("/api/parties/connection?from={wife}&to={firm}");
    let found = me.get(&way).await;
    let steps = found["ways"][0]["steps"].as_array().unwrap();
    assert_eq!(
        names(&json!(steps)),
        ["Trần Thị Bích", "Nguyễn Văn An", "Công ty Hoà Phát Long"]
    );
    let work = &steps[2]["link"]["relations"][0];
    assert_eq!(
        (&work["field"], &work["note"]),
        (&json!("employment.org"), &json!("Kỹ sư"))
    );

    let set = me
        .ok("PUT", "/api/parties/self", json!({ "party_id": own }))
        .await;
    assert_eq!(set["party"]["name"], "Nguyễn Văn An");
    let (status, _) = me
        .call("PUT", "/api/parties/self", json!({ "party_id": firm }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let found = me.get(&way).await;
    assert_eq!(found["ways"], json!([]));
    assert_eq!(found["left_out"][0]["why"], "myself");
    assert_eq!(found["left_out"][0]["party"]["id"], json!(own));
    let found = me.get(&format!("{way}&include=myself")).await;
    assert_eq!(found["ways"].as_array().unwrap().len(), 1);
    let groups = me.get("/api/parties/clusters").await;
    assert!(
        !names(&groups["nodes"]).contains(&"Nguyễn Văn An"),
        "{groups}"
    );

    // Left out of the diagram for good, until put back.
    let uri = format!("/api/parties/{wife}/diagram");
    me.ok("PUT", &uri, json!({ "off_diagram": true })).await;
    assert_eq!(
        names(&me.around(&own, "").await["nodes"]),
        ["Công ty Hoà Phát Long"]
    );
    me.ok("PUT", &uri, json!({ "off_diagram": false })).await;
    assert_eq!(
        me.around(&own, "").await["nodes"].as_array().unwrap().len(),
        2
    );
}

#[tokio::test]
async fn names_are_found_where_they_are_written() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let an = me
        .party(
            "person",
            "Nguyễn Văn An",
            json!([{ "field": "name.alias", "value": "Tí Còi" }]),
        )
        .await;
    me.party("person", "Lê Thị Hoa", json!([])).await;
    me.party("person", "Lê Thị Hòa", json!([])).await;
    let paper = me
        .document("Sổ tay 😀.pdf", "😀 Gửi ông Nguyễn Văn An. Anh An ký.")
        .await;
    me.settle_down().await;
    let found = me
        .get(&format!("/api/parties/documents/{paper}/names"))
        .await;
    assert_eq!(
        found["names"][0]["spans"][0],
        json!({ "start": 11, "end": 24 }),
        "{found}"
    );

    let body =
        json!({ "names": ["nguyen van an", "Tí Còi", "Sổ tay 😀", "Lê Thị Hoa", "Không Ai Cả"] });
    let found = me.ok("POST", "/api/parties/resolve", body).await;
    assert_eq!(found[0]["party"]["id"], json!(an));
    assert_eq!(found[1]["party"]["id"], json!(an));
    assert_eq!(found[2]["document"]["id"], json!(paper), "{found}");
    assert_eq!(found[3]["party"], Value::Null);
    assert_eq!(found[3]["candidates"].as_array().unwrap().len(), 2);
    assert_eq!(found[4]["party"], Value::Null);

    let comment = json!({ "content": "Hỏi lại [[Nguyễn Văn An]] về tờ này" });
    me.ok(
        "POST",
        &format!("/api/comments/documents/{paper}/comments"),
        comment,
    )
    .await;
    let hoa = me
        .party(
            "person",
            "Đỗ Xuân Hải",
            json!([
                { "field": "occupation", "value": "Thợ mộc", "note": "học nghề với Tí Còi" },
                { "field": "id.passport", "value": "B1234567", "note": "Nguyễn Văn An giữ hộ" },
            ]),
        )
        .await;
    // The document counts once it is known who is meant.
    let uri = format!("/api/parties/{an}/mentions");
    assert_eq!(me.get(&uri).await["document_total"], 0);
    me.settle("person", "Nguyễn Văn An", "link", Some(&an))
        .await;
    let mentions = me.get(&uri).await;
    let list = mentions["mentions"].as_array().unwrap();
    let places: Vec<&str> = list.iter().map(|m| m["place"].as_str().unwrap()).collect();
    assert_eq!(places, ["comment", "record_note", "text"], "{mentions}");
    assert_eq!(list[1]["party"]["id"], json!(hoa));
    assert!(list[0]["quote"].as_str().unwrap().contains("Nguyễn Văn An"));
}

#[tokio::test]
async fn another_users_records_and_documents_are_out_of_reach() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let other = Session::new(&ctx).await;
    let an = me.party("person", "Nguyễn Văn An", json!([])).await;
    let paper = me.document("a.pdf", MARRIAGE).await;
    let mine = other.party("person", "Hồ Lan", json!([])).await;
    for uri in [
        format!("/api/parties/{an}/around"),
        format!("/api/parties/{an}/family"),
        format!("/api/parties/{an}/mentions"),
        format!("/api/parties/connection?from={mine}&to={an}"),
        format!("/api/parties/evidence?a={mine}&b={an}"),
        format!("/api/parties/clusters?within={an}"),
        format!("/api/parties/documents/{paper}/around"),
        format!("/api/parties/documents/{paper}/names"),
    ] {
        let (status, _) = other.call("GET", &uri, Value::Null).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
    }
    for (uri, body) in [
        ("/api/parties/self".to_string(), json!({ "party_id": an })),
        (
            format!("/api/parties/{an}/diagram"),
            json!({ "off_diagram": true }),
        ),
    ] {
        let (status, _) = other.call("PUT", &uri, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
    }
    let body = json!({ "names": ["Nguyễn Văn An"] });
    let found = other.ok("POST", "/api/parties/resolve", body).await;
    assert_eq!(found[0]["party"], Value::Null);
    assert_eq!(other.get("/api/parties/linking").await["pending"], 0);
    let groups = other.get("/api/parties/clusters").await;
    assert_eq!(names(&groups["nodes"]), Vec::<&str>::new(), "{groups}");
    assert_eq!(groups["alone"], 1);
}
