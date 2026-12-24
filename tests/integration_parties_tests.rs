//! People and organisations: records, links to documents, review and address books.

use axum::http::StatusCode;
use serde_json::{json, Value};
use tower::util::ServiceExt;
use uuid::Uuid;
use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use readur::knowledge::worker;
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

    async fn raw(&self, method: &str, uri: &str, body: String) -> (StatusCode, String) {
        let request = axum::http::Request::builder()
            .method(method)
            .uri(uri)
            .header("authorization", format!("Bearer {}", self.token))
            .header("content-type", "application/json")
            .body(axum::body::Body::from(body))
            .unwrap();
        let response = self.ctx.app().clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, String::from_utf8(bytes.to_vec()).unwrap())
    }

    async fn call(&self, method: &str, uri: &str, body: Value) -> (StatusCode, Value) {
        let (status, text) = self.raw(method, uri, body.to_string()).await;
        (status, serde_json::from_str(&text).unwrap_or(Value::Null))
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
        id(&self.ok("POST", "/api/parties", body).await)
    }

    async fn document(&self, name: &str, text: &str) -> Uuid {
        let mut doc = document_helpers::create_test_document(self.user);
        doc.file_hash = Some(Uuid::new_v4().simple().to_string());
        doc.original_filename = name.into();
        doc.ocr_text = Some(text.into());
        self.ctx.state().db.create_document(doc).await.unwrap().id
    }

    /// Makes `server` the model, then analyses `document`.
    async fn analyse(&self, server: &MockServer, document: Uuid) {
        let body = json!({ "name": format!("Test {}", Uuid::new_v4()), "kind": "openai_compatible",
                           "model": "small", "is_active": true, "base_url": format!("{}/v1", server.uri()) });
        self.ok("POST", "/api/knowledge/providers", body).await;
        self.again(document).await;
    }

    async fn again(&self, document: Uuid) {
        let db = &self.ctx.state().db;
        db.enqueue_analysis_after_ocr(document).await.unwrap();
        assert_eq!(
            worker::drain_once(db).await.unwrap(),
            worker::Drained::Tried(1)
        );
    }

    /// `(name, roles, reason)` of the document's parties.
    async fn parties_of(&self, document: Uuid) -> Vec<(String, Value, Value)> {
        let found = self
            .get(&format!("/api/parties/documents/{document}"))
            .await;
        let parties = found["parties"].as_array().unwrap().iter();
        parties
            .map(|p| {
                let name = p["party"]["name"].as_str().unwrap().to_string();
                (name, p["roles"].clone(), p["reason"].clone())
            })
            .collect()
    }
}

fn id(record: &Value) -> String {
    record["id"].as_str().expect("a record").to_string()
}

fn fact<'v>(record: &'v Value, field: &str) -> &'v Value {
    let facts = record["facts"].as_array().unwrap();
    facts
        .iter()
        .find(|f| f["field"] == field)
        .unwrap_or_else(|| panic!("no {field} in {record}"))
}

/// A model that answers `entities` to the first question about a text holding `marker`, and
/// `facts` to the second.
async fn model(server: &MockServer, marker: &'static str, entities: Value, facts: Value) {
    let reply = |answer: Value| {
        ResponseTemplate::new(200)
            .set_body_json(json!({ "choices": [{ "message": { "content": answer.to_string() } }] }))
    };
    let first = json!({ "title": "Giấy tờ", "summary": "Tóm tắt.", "entities": entities });
    for (question, answer) in [
        ("You file documents", first),
        ("You read one document", json!({ "facts": facts })),
    ] {
        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .and(body_string_contains(marker))
            .and(body_string_contains(question))
            .respond_with(reply(answer))
            .mount(server)
            .await;
    }
}

#[tokio::test]
async fn a_record_grows_fact_by_fact() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let father = me.party("person", "Nguyễn Văn Bình", json!([])).await;
    let son = me
        .party(
            "person",
            "Nguyễn Văn An",
            json!([
                { "field": "birth.date", "value": "12/3/1985" },
                { "field": "id.national", "value": "001 085 000 123" },
                { "field": "rel.father", "related_party_id": father },
            ]),
        )
        .await;
    let uri = format!("/api/parties/{son}");

    let record = me.get(&uri).await;
    assert_eq!(fact(&record, "birth.date")["start_min"], "1985-03-12");
    let number = fact(&record, "id.national");
    assert_eq!(
        (&number["value"], &number["masked"]),
        (&json!("••••123"), &json!(true))
    );
    let open = me.get(&format!("{uri}?reveal=true")).await;
    assert_eq!(fact(&open, "id.national")["value"], "001 085 000 123");
    assert_eq!(fact(&open, "id.national")["warning"], Value::Null);

    // The relation is seen from the other end.
    let other = me.get(&format!("/api/parties/{father}")).await;
    assert_eq!(other["incoming"][0]["party"]["name"], "Nguyễn Văn An");
    assert_eq!(other["incoming"][0]["label"]["vi"], "Con");

    // One birth date at a time; correcting it shows the ID number does not fit.
    let more = json!({ "field": "birth.date", "start": "1986" });
    let (status, _) = me.call("POST", &format!("{uri}/facts"), more).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let birth = id(fact(&record, "birth.date"));
    let changed = me
        .ok(
            "PATCH",
            &format!("/api/parties/facts/{birth}"),
            json!({ "start": "1986", "note": "theo hộ khẩu" }),
        )
        .await;
    assert_eq!(fact(&changed, "id.national")["warning"], "id_birth_year");
    assert_eq!(fact(&changed, "birth.date")["note"], "theo hộ khẩu");
    let (status, _) = me
        .call(
            "PATCH",
            &format!("/api/parties/facts/{birth}"),
            json!({ "colour": "red" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Phones may be many, but not twice the same.
    for (number, expected) in [
        ("0912 345 678", StatusCode::CREATED),
        ("0987654321", StatusCode::CREATED),
        ("+84912345678", StatusCode::CONFLICT),
    ] {
        let body = json!({ "field": "phone", "value": number });
        let (status, _) = me.call("POST", &format!("{uri}/facts"), body).await;
        assert_eq!(status, expected, "{number}");
    }
    let (status, _) = me
        .call(
            "POST",
            &format!("{uri}/facts"),
            json!({ "field": "nope", "value": "x" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Found by accentless name, by phone however written, and by ID number.
    for query in ["van%20an", "%2B84%20912%20345%20678", "001085000123"] {
        let page = me.get(&format!("/api/parties?query={query}")).await;
        assert_eq!(page["total"], 1, "{query}: {page}");
        assert_eq!(page["parties"][0]["name"], "Nguyễn Văn An");
    }
    // People are listed by given name: An before Bình.
    let page = me.get("/api/parties?kind=person").await;
    assert_eq!(page["parties"][0]["name"], "Nguyễn Văn An");

    // The old name still finds the renamed record.
    me.ok("PATCH", &uri, json!({ "name": "Nguyễn Hoài An" }))
        .await;
    assert_eq!(
        me.get("/api/parties?query=nguyen%20van%20an").await["total"],
        1
    );

    me.ok(
        "DELETE",
        &format!("/api/parties/facts/{birth}"),
        Value::Null,
    )
    .await;
    me.ok("DELETE", &uri, Value::Null).await;
    assert_eq!(
        me.call("GET", &uri, Value::Null).await.0,
        StatusCode::NOT_FOUND
    );
    let other = me.get(&format!("/api/parties/{father}")).await;
    assert_eq!(other["incoming"], json!([]));
}

#[tokio::test]
async fn analysis_links_what_is_certain_and_asks_about_the_rest() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let server = MockServer::start().await;
    let entities = json!([
        { "kind": "organization", "name": "CÔNG TY VIỄN THÔNG", "role": "seller", "number": "0100109106" },
        { "kind": "person", "name": "Nguyễn Văn An", "role": "buyer", "number": "" },
        { "kind": "person", "name": "Trần Thị Cúc", "role": "mentioned", "number": "" },
    ]);
    model(
        &server,
        "HD-ONE",
        entities.clone(),
        json!([
            { "name": "Nguyễn Văn An", "field": "address.current", "value": "12 Lý Thường Kiệt", "quote": "Địa chỉ: 12 Lý Thường Kiệt" },
            { "name": "Nguyễn Văn An", "field": "occupation", "value": "Bác sĩ", "quote": "Nghề nghiệp: bác sĩ" },
        ]),
    )
    .await;
    model(&server, "HD-TWO", entities, json!([])).await;
    let text =
        "HD-ONE bán cho Nguyễn Văn An. Địa chỉ: 12 Lý Thường Kiệt. MST 0100109106. Trần Thị Cúc";
    let first = me.document("hoadon1.pdf", text).await;
    me.analyse(&server, first).await;

    // A valid tax code makes the organisation; people are asked about.
    let made = me.parties_of(first).await;
    assert_eq!(
        made,
        [(
            "CÔNG TY VIỄN THÔNG".to_string(),
            json!(["seller"]),
            json!("0100109106")
        )]
    );
    let review = me.get("/api/parties/review").await;
    assert_eq!(review["mention_total"], 2, "{review}");
    assert_eq!(
        review["proposals"],
        json!([]),
        "the proposal waits for the name"
    );

    let people = me.get("/api/parties/review?kind=person").await;
    assert_eq!(people["mention_total"], 2);
    let others = me.get("/api/parties/review?kind=organization").await;
    assert_eq!(others["mention_total"], 0);

    let decision =
        |name: &str, action: &str| json!({ "kind": "person", "name": name, "action": action });
    let an = me
        .ok(
            "POST",
            "/api/parties/mentions",
            decision("Nguyễn Văn An", "create"),
        )
        .await;
    let ignored = me
        .ok(
            "POST",
            "/api/parties/mentions",
            decision("Trần Thị Cúc", "ignore"),
        )
        .await;
    assert_eq!(ignored, Value::Null);
    let review = me.get("/api/parties/review").await;
    assert_eq!(review["mention_total"], 0);
    // What the document does not say (the job) was never proposed.
    assert_eq!(review["proposal_total"], 1, "{review}");
    let proposal = &review["proposals"][0];
    assert_eq!(proposal["quote"], "Địa chỉ: 12 Lý Thường Kiệt");
    assert_eq!(proposal["document"]["id"], first.to_string());
    let decide = |accept: bool| json!({ "fact_ids": [proposal["id"]], "accept": accept });
    assert_eq!(
        me.ok("POST", "/api/parties/facts/decide", decide(true))
            .await,
        1
    );
    let record = me.get(&format!("/api/parties/{}", id(&an))).await;
    assert_eq!(fact(&record, "address.current")["status"], "accepted");

    // The next document follows the decisions, and does not repeat what is known.
    let second = me.document("hoadon2.pdf", "HD-TWO MST 0100109106").await;
    me.again(second).await;
    let names: Vec<String> = me
        .parties_of(second)
        .await
        .into_iter()
        .map(|p| p.0)
        .collect();
    assert_eq!(names, ["Nguyễn Văn An", "CÔNG TY VIỄN THÔNG"]);
    me.again(first).await;
    let review = me.get("/api/parties/review").await;
    assert_eq!(
        (&review["mention_total"], &review["proposal_total"]),
        (&json!(0), &json!(0))
    );

    // A removed link stays removed, a hand-made role stays.
    let link = |document: Uuid| format!("/api/parties/documents/{document}/{}", id(&an));
    me.ok("DELETE", &link(second), Value::Null).await;
    me.ok("PUT", &link(first), json!({ "roles": ["party_b"] }))
        .await;
    me.again(second).await;
    me.again(first).await;
    assert_eq!(me.parties_of(second).await.len(), 1);
    let kept: Vec<_> = me.parties_of(first).await;
    let kept: Vec<_> = kept.iter().map(|p| (p.0.as_str(), &p.1)).collect();
    assert_eq!(
        kept,
        [
            ("Nguyễn Văn An", &json!(["party_b"])),
            ("CÔNG TY VIỄN THÔNG", &json!(["seller"])),
        ]
    );
    let (status, _) = me
        .call("PUT", &link(first), json!({ "roles": ["boss"] }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let page = me.get(&format!("/api/parties/{}/documents", id(&an))).await;
    assert_eq!(
        (&page["total"], &page["documents"][0]["name"]),
        (&json!(1), &json!("hoadon1.pdf"))
    );
}

#[tokio::test]
async fn numbers_link_documents_without_a_model() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let db = &ctx.state().db;
    let early = me
        .document("cu.pdf", "Số CCCD: 001.085.000.123 cấp ngày 1/1/2021")
        .await;
    me.document("khac.pdf", "Số 9001085000123").await;
    // Making the record finds the documents already there.
    let an = me
        .party(
            "person",
            "Nguyễn Văn An",
            json!([{ "field": "id.national", "value": "001085000123" }]),
        )
        .await;
    assert_eq!(me.parties_of(early).await[0].0, "Nguyễn Văn An");
    let later = me.document("moi.pdf", "căn cước 001085000123").await;
    db.settle_document_parties(later).await.unwrap();
    assert_eq!(
        me.get(&format!("/api/parties/{an}")).await["document_count"],
        2
    );
}

#[tokio::test]
async fn merging_is_undone_without_loss() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let phone = json!([{ "field": "phone", "value": "0912345678" }]);
    let a = me.party("person", "Nguyễn Văn An", phone.clone()).await;
    let b = me.party("person", "Anh An", phone).await;
    let org = me.party("organization", "EVN", json!([])).await;
    let document = me.document("x.pdf", "x").await;
    for id in [&a, &b] {
        me.ok(
            "PUT",
            &format!("/api/parties/documents/{document}/{id}"),
            json!({}),
        )
        .await;
    }
    let review = me.get("/api/parties/review").await;
    assert_eq!(review["duplicates"][0]["reason"], "0912345678");

    let other = |id: &str| json!({ "party_id": id });
    let (status, _) = me
        .call("POST", &format!("/api/parties/{a}/merge"), other(&org))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let merged = me
        .ok("POST", &format!("/api/parties/{a}/merge"), other(&b))
        .await;
    assert_eq!(merged["merged"][0]["name"], "Anh An");
    assert_eq!(merged["document_count"], 1);
    assert_eq!(merged["facts"].as_array().unwrap().len(), 2);
    // The merged record is reached by its old id and its old name.
    assert_eq!(id(&me.get(&format!("/api/parties/{b}")).await), a);
    assert_eq!(
        id(&me.get("/api/parties?query=anh%20an").await["parties"][0]),
        a
    );
    assert_eq!(me.parties_of(document).await.len(), 1);

    let apart = me
        .ok("POST", &format!("/api/parties/{b}/separate"), json!({}))
        .await;
    assert_eq!(
        (id(&apart), &apart["document_count"]),
        (b.clone(), &json!(1))
    );
    // Told apart, they are not offered again.
    assert_eq!(me.get("/api/parties/review").await["duplicates"], json!([]));
}

#[tokio::test]
async fn dates_come_up_and_are_reminded_once() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let in_days = |n| chrono::Local::now().date_naive() + chrono::Days::new(n);
    let written = |d: chrono::NaiveDate| d.format("%d/%m/%Y").to_string();
    me.party(
        "person",
        "Nguyễn Văn An",
        json!([{ "field": "id.passport", "value": "B1234567", "end": written(in_days(20)) },
               { "field": "id.driver", "value": "7901234567", "end": written(in_days(50)) }]),
    )
    .await;
    let dates = me.get("/api/parties/dates?days=30").await;
    assert_eq!(dates.as_array().unwrap().len(), 1, "{dates}");
    assert_eq!(
        (&dates[0]["kind"], &dates[0]["field"]),
        (&json!("expiry"), &json!("id.passport"))
    );
    let db = &ctx.state().db;
    assert_eq!(readur::parties::reminders::send_due(db).await.unwrap(), 1);
    assert_eq!(readur::parties::reminders::send_due(db).await.unwrap(), 0);
    let sent = me.get("/api/notifications").await;
    assert!(
        sent[0]["title"].as_str().unwrap().contains("Hộ chiếu"),
        "{sent}"
    );
}

#[tokio::test]
async fn an_address_book_goes_in_and_comes_out() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    me.party(
        "person",
        "Nguyễn Văn An",
        json!([{ "field": "phone", "value": "0912345678" }]),
    )
    .await;
    let vcards = "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Anh An\r\nTEL:+84912345678\r\nEMAIL:an@example.com\r\nEND:VCARD\r\n\
                  BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Trần Thị Cúc\r\nTEL:0900000001\r\nORG:EVN\r\nEND:VCARD\r\n";
    let (status, outcome) = me.raw("POST", "/api/parties/import", vcards.into()).await;
    assert_eq!(status, StatusCode::OK, "{outcome}");
    let outcome: Value = serde_json::from_str(&outcome).unwrap();
    assert_eq!(
        (&outcome["created"], &outcome["updated"]),
        (&json!(1), &json!(1))
    );
    let again = me.raw("POST", "/api/parties/import", vcards.into()).await.1;
    let again: Value = serde_json::from_str(&again).unwrap();
    assert_eq!(
        (&again["created"], &again["facts_added"]),
        (&json!(0), &json!(0)),
        "{again}"
    );
    // The employer is related as soon as it has a record.
    let evn = me.party("organization", "EVN", json!([])).await;
    let evn = me.get(&format!("/api/parties/{evn}")).await;
    assert_eq!(evn["incoming"][0]["party"]["name"], "Trần Thị Cúc");

    let (_, vcf) = me
        .raw("GET", "/api/parties/export?format=vcard", String::new())
        .await;
    assert!(
        vcf.contains("FN:Nguyễn Văn An\r\n") && vcf.contains("EMAIL:an@example.com\r\n"),
        "{vcf}"
    );
    let (_, csv) = me
        .raw(
            "GET",
            "/api/parties/export?format=csv&kind=person",
            String::new(),
        )
        .await;
    let back = readur::parties::exchange::read_csv(&csv).unwrap();
    assert_eq!(back.len(), 2);
    let (status, _) = me
        .raw("POST", "/api/parties/import", "a,b\n1,2\n".into())
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn records_of_others_are_out_of_reach() {
    let ctx = TestContext::new().await;
    let (me, they) = (Session::new(&ctx).await, Session::new(&ctx).await);
    let theirs = they
        .party(
            "person",
            "Nguyễn Văn An",
            json!([{ "field": "phone", "value": "0912345678" }]),
        )
        .await;
    let mine = me.party("person", "Trần Văn Bình", json!([])).await;
    let their_document = they.document("x.pdf", "x").await;
    let my_document = me.document("y.pdf", "y").await;
    let their_fact = id(fact(
        &they.get(&format!("/api/parties/{theirs}")).await,
        "phone",
    ));
    let party = json!({ "party_id": theirs });
    for (method, uri, body) in [
        ("GET", format!("/api/parties/{theirs}"), Value::Null),
        (
            "PATCH",
            format!("/api/parties/{theirs}"),
            json!({ "name": "x" }),
        ),
        ("DELETE", format!("/api/parties/{theirs}"), Value::Null),
        (
            "GET",
            format!("/api/parties/{theirs}/documents"),
            Value::Null,
        ),
        (
            "POST",
            format!("/api/parties/{theirs}/facts"),
            json!({ "field": "note", "value": "x" }),
        ),
        (
            "PATCH",
            format!("/api/parties/facts/{their_fact}"),
            json!({ "value": "1" }),
        ),
        (
            "DELETE",
            format!("/api/parties/facts/{their_fact}"),
            Value::Null,
        ),
        ("POST", format!("/api/parties/{mine}/merge"), party.clone()),
        (
            "POST",
            format!("/api/parties/{mine}/distinct"),
            party.clone(),
        ),
        ("POST", format!("/api/parties/{theirs}/separate"), json!({})),
        (
            "GET",
            format!("/api/parties/documents/{their_document}"),
            Value::Null,
        ),
        (
            "PUT",
            format!("/api/parties/documents/{their_document}/{mine}"),
            json!({}),
        ),
        (
            "PUT",
            format!("/api/parties/documents/{my_document}/{theirs}"),
            json!({}),
        ),
        (
            "DELETE",
            format!("/api/parties/documents/{my_document}/{theirs}"),
            Value::Null,
        ),
    ] {
        let (status, answer) = me.call(method, &uri, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}: {answer}");
    }
    for body in [
        json!({ "field": "rel.father", "related_party_id": theirs }),
        json!({ "field": "note", "value": "x", "document_id": their_document }),
    ] {
        let (status, _) = me
            .call("POST", &format!("/api/parties/{mine}/facts"), body)
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let decided = json!({ "fact_ids": [their_fact], "accept": false });
    assert_eq!(me.ok("POST", "/api/parties/facts/decide", decided).await, 0);
    assert_eq!(me.get("/api/parties").await["total"], 1);
    let (_, vcf) = me
        .raw("GET", "/api/parties/export?format=vcard", String::new())
        .await;
    assert!(!vcf.contains("0912345678"));
}

#[tokio::test]
async fn private_papers_stay_on_the_local_network() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let provider = |name: &str, more: Value| {
        let mut body = json!({ "name": name, "kind": "openai_compatible", "model": "m", "is_active": true,
                               "base_url": "https://ai.example.com/v1" });
        body.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        body
    };
    me.ok(
        "POST",
        "/api/knowledge/providers",
        provider("Cloud", json!({})),
    )
    .await;
    let document = me
        .document("scan.jpg", "CĂN CƯỚC CÔNG DÂN\nSố 001085000123")
        .await;
    me.again(document).await;
    let seen = me
        .get(&format!("/api/knowledge/documents/{document}"))
        .await;
    assert_eq!(seen["profile"]["analysis_status"], "failed");
    let why = seen["profile"]["analysis_error"].as_str().unwrap();
    assert!(why.starts_with("not sent"), "{why}");
}

#[tokio::test]
async fn an_import_keeps_people_with_one_phone_apart() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let phone = json!([{ "field": "phone", "value": "0912345678" },
                       { "field": "birth.date", "start": "5/3/1950" }]);
    me.party("person", "Nguyễn Văn An", phone).await;
    let card = |name: &str, more: &str| {
        format!("BEGIN:VCARD\r\nVERSION:3.0\r\nFN:{name}\r\nTEL:0912345678\r\n{more}END:VCARD\r\n")
    };
    let import = |cards: String| async {
        let (status, outcome) = me.raw("POST", "/api/parties/import", cards).await;
        assert_eq!(status, StatusCode::OK, "{outcome}");
        serde_json::from_str::<Value>(&outcome).unwrap()
    };
    // Who shares the phone of the house is not who has it.
    let house = card("Lê Thị Bình", "") + &card("Nguyễn Văn Cường", "");
    let outcome = import(house.clone()).await;
    assert_eq!(
        (&outcome["created"], &outcome["updated"]),
        (&json!(2), &json!(0)),
        "{outcome}"
    );
    let again = import(house).await;
    assert_eq!(
        (&again["created"], &again["facts_added"]),
        (&json!(0), &json!(0)),
        "{again}"
    );
    assert_eq!(me.get("/api/parties").await["total"], 3);

    // Another birthday is another person, whose name is the same.
    let outcome = import(card("Nguyễn Văn An", "BDAY:1951-03-05\r\n")).await;
    assert_eq!(outcome["created"], 1, "{outcome}");

    // A value that is in the way of a recorded one is told, not dropped in silence.
    let csv = "name,phone,birth.place\nNguyễn Văn Cường,0912345678,";
    import(format!("{csv}Huế")).await;
    let outcome = import(format!("{csv}Hà Nội")).await;
    let skipped = outcome["skipped"].to_string();
    assert!(
        skipped.contains("Nguyễn Văn Cường") && skipped.contains("birth.place"),
        "{outcome}"
    );
}

#[tokio::test]
async fn what_others_say_about_a_deleted_record_stays() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let evn = me.party("organization", "EVN", json!([])).await;
    let branch = me.party("organization", "EVN Hà Nội", json!([])).await;
    let merge = json!({ "party_id": branch });
    let job = |of: &str, more: Value| {
        let mut job = json!({ "field": "employment.org", "related_party_id": of, "start": "2010", "end": "2015" });
        job.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        job
    };
    let an = me
        .party(
            "person",
            "Nguyễn Văn An",
            json!([
                job(&evn, json!({ "value": "Kỹ sư" })),
                job(&branch, json!({}))
            ]),
        )
        .await;
    me.ok("POST", &format!("/api/parties/{evn}/merge"), merge)
        .await;
    me.ok("DELETE", &format!("/api/parties/{evn}"), Value::Null)
        .await;

    let record = me.get(&format!("/api/parties/{an}")).await;
    let jobs: Vec<&Value> = record["facts"].as_array().unwrap().iter().collect();
    let jobs: Vec<_> = jobs
        .iter()
        .filter(|f| f["field"] == "employment.org")
        .collect();
    assert_eq!(jobs.len(), 2, "{record}");
    for job in &jobs {
        assert_eq!(
            (&job["value"], &job["related"], &job["start"], &job["end"]),
            (&json!("EVN"), &Value::Null, &json!("2010"), &json!("2015")),
            "{job}"
        );
    }
    assert!(jobs.iter().any(|j| j["note"] == "Kỹ sư"), "{record}");

    // Made again, it is related again.
    let evn = me.party("organization", "EVN", json!([])).await;
    let evn = me.get(&format!("/api/parties/{evn}")).await;
    assert_eq!(evn["incoming"][0]["party"]["name"], "Nguyễn Văn An");
}

#[tokio::test]
async fn numbers_of_people_are_shown_by_their_end() {
    let ctx = TestContext::new().await;
    let me = Session::new(&ctx).await;
    let server = MockServer::start().await;
    let entities = json!([
        { "kind": "person", "name": "Trần Thị Cúc", "role": "buyer", "number": "001185000456" },
        { "kind": "organization", "name": "CÔNG TY VIỄN THÔNG", "role": "seller", "number": "0100109106" },
    ]);
    model(&server, "HD-ONE", entities, json!([])).await;
    let paper = me
        .document(
            "hd.pdf",
            "HD-ONE CCCD 001185000456, 001085000123 MST 0100109106",
        )
        .await;
    let national = json!([{ "field": "id.national", "value": "001085000123" }]);
    me.party("person", "Nguyễn Văn An", national).await;
    me.analyse(&server, paper).await;

    let shown = me.get(&format!("/api/parties/documents/{paper}")).await;
    let review = me.get("/api/parties/review").await;
    for answer in [&shown, &review] {
        let text = answer.to_string();
        assert!(!text.contains("001185000456"), "{text}");
        assert!(!text.contains("001085000123"), "{text}");
    }
    // The tax code of a company is public, and says why it is linked.
    assert!(shown.to_string().contains("0100109106"), "{shown}");
    assert_eq!(review["mention_total"], 1, "{review}");
    let revealed = me.get("/api/parties/review?reveal=true").await;
    assert_eq!(revealed["mentions"][0]["numbers"], json!(["001185000456"]));
}
