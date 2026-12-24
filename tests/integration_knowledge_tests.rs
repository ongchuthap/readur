//! Document metadata, links and AI analysis, against a mocked model.

use axum::http::StatusCode;
use serde_json::{json, Value};
use tower::util::ServiceExt;
use uuid::Uuid;
use wiremock::matchers::{body_partial_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use readur::knowledge::worker::{self, Drained};
use readur::test_utils::{document_helpers, TestContext};

struct Session<'a> {
    ctx: &'a TestContext,
    user: Uuid,
    token: String,
}

impl<'a> Session<'a> {
    async fn user(ctx: &'a TestContext) -> Self {
        let auth = ctx.auth_helper();
        let user = auth.create_test_user().await;
        let token = auth.login_user(&user.username, &user.password).await;
        Self {
            ctx,
            user: user.user_response.id,
            token,
        }
    }

    async fn admin(ctx: &'a TestContext) -> Self {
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
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn document(&self, name: &str, text: &str) -> Uuid {
        let mut doc = document_helpers::create_test_document(self.user);
        doc.file_hash = Some(Uuid::new_v4().simple().to_string());
        doc.original_filename = name.into();
        doc.ocr_text = Some(text.into());
        self.ctx.state().db.create_document(doc).await.unwrap().id
    }

    async fn knowledge(&self, id: Uuid) -> Value {
        let (status, body) = self
            .call(
                "GET",
                &format!("/api/knowledge/documents/{id}"),
                Value::Null,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body
    }

    async fn provider(&self, settings: Value) -> Value {
        let mut body = json!({ "name": "Test", "kind": "openai_compatible", "model": "small", "is_active": true });
        body.as_object_mut()
            .unwrap()
            .extend(settings.as_object().unwrap().clone());
        let (status, saved) = self.call("POST", "/api/knowledge/providers", body).await;
        assert_eq!(status, StatusCode::CREATED, "{saved}");
        saved
    }

    /// Queues `id` as finished OCR does, then lets the worker run once.
    async fn analyse(&self, id: Uuid) {
        assert_eq!(self.come_to(id).await, Drained::Tried(1));
    }

    /// The same, for what the run came to.
    async fn come_to(&self, id: Uuid) -> Drained {
        let db = &self.ctx.state().db;
        db.enqueue_analysis_after_ocr(id).await.unwrap();
        worker::drain_once(db).await.unwrap()
    }
}

fn answer(title: &str, entities: &[(&str, &str)]) -> Value {
    let entities: Vec<Value> = entities
        .iter()
        .map(|(k, n)| json!({ "kind": k, "name": n }))
        .collect();
    json!({
        "title": title, "summary": "Tóm tắt.", "document_type": "invoice", "language": "vi",
        "correspondent": "EVN Hà Nội", "document_date": "2026-03-15",
        "tags": ["Hóa đơn", "điện"], "entities": entities,
    })
}

fn openai_reply(answer: &Value) -> ResponseTemplate {
    ResponseTemplate::new(200)
        .set_body_json(json!({ "choices": [{ "message": { "content": answer.to_string() } }] }))
}

/// A model that answers `answer` to prompts containing `marker`.
async fn model(server: &MockServer, marker: &'static str, answer: Value) {
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(wiremock::matchers::body_string_contains(marker))
        .respond_with(openai_reply(&answer))
        .mount(server)
        .await;
}

#[tokio::test]
async fn analysis_fills_metadata_tags_and_links() {
    let ctx = TestContext::new().await;
    let me = Session::admin(&ctx).await;
    let server = MockServer::start().await;
    model(
        &server,
        "BILL-TEXT",
        answer(
            "Hóa đơn điện 3/2026",
            &[("identifier", "HD-77"), ("organization", "EVN")],
        ),
    )
    .await;
    model(
        &server,
        "PAID-TEXT",
        answer("Biên lai", &[("identifier", "hd-77"), ("person", "An")]),
    )
    .await;
    model(
        &server,
        "ELSE-TEXT",
        answer("Khác", &[("organization", "EVN"), ("person", "Bình")]),
    )
    .await;
    me.provider(json!({ "base_url": format!("{}/v1", server.uri()) }))
        .await;
    let (_, label) = me
        .call(
            "POST",
            "/api/labels",
            json!({ "name": "hóa Đơn", "color": "#ff0000" }),
        )
        .await;

    let bill = me.document("scan1.pdf", "BILL-TEXT").await;
    let paid = me.document("scan2.pdf", "PAID-TEXT").await;
    let unrelated = me.document("scan3.pdf", "ELSE-TEXT").await;
    for id in [bill, unrelated, paid] {
        me.analyse(id).await;
    }

    let k = me.knowledge(bill).await;
    assert_eq!(
        k["profile"]["name"], "scan1.pdf",
        "not renamed unless asked: {k}"
    );
    assert_eq!(k["profile"]["suggested_name"], "Hóa đơn điện 3-2026.pdf");
    assert_eq!(k["profile"]["correspondent"], "EVN Hà Nội");
    assert_eq!(k["profile"]["document_date"], "2026-03-15");
    assert_eq!(k["profile"]["analysis_status"], "completed");
    let links = k["links"].as_array().unwrap();
    assert_eq!(links.len(), 1, "one shared organisation is not a link: {k}");
    assert_eq!(links[0]["document_id"], json!(paid));
    assert_eq!(links[0]["origin"], "auto");
    assert!(links[0]["reason"]
        .as_str()
        .unwrap()
        .eq_ignore_ascii_case("hd-77"));

    let (_, labels) = me
        .call("GET", &format!("/api/labels/documents/{bill}"), Value::Null)
        .await;
    let names: Vec<&str> = labels
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["name"].as_str().unwrap())
        .collect();
    assert!(
        names.contains(&"hóa Đơn") && names.contains(&"điện"),
        "{names:?} (label {label})"
    );
    assert_eq!(names.len(), 2, "the existing label is reused: {names:?}");

    // A removed link stays removed when the document is analysed again.
    let link = links[0]["id"].as_str().unwrap();
    let (status, _) = me
        .call(
            "DELETE",
            &format!("/api/knowledge/links/{link}"),
            Value::Null,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    me.analyse(paid).await;
    assert_eq!(me.knowledge(paid).await["links"], json!([]));
    let (_, linked) = me
        .call(
            "POST",
            &format!("/api/knowledge/documents/{bill}/links"),
            json!({ "target_id": paid, "reason": "Thanh toán" }),
        )
        .await;
    assert_eq!(linked["links"][0]["origin"], "user", "{linked}");
}

const DECISION: &str = "ỦY BAN NHÂN DÂN TỈNH SAO MAI   CỘNG HÒA XÃ HỘI CHỦ NGHĨA VIỆT NAM
Số: 1204/QĐ-UBND   Độc lập - Tự do - Hạnh phúc
Sao Mai, ngày 07 tháng 5 năm 2025
QUYẾT ĐỊNH
Về việc trồng cây xanh tại các trường học
Căn cứ Nghị định số 63/2010/NĐ-CP ngày 08 tháng 6 năm 2010 của Chính phủ;
Nơi nhận:
- Lưu: VT.
TM. ỦY BAN NHÂN DÂN
CHỦ TỊCH
Nguyễn Văn Bưởi
";

/// What a decision says of itself is shown without a model, is not overruled by one, and gives
/// way to what is entered by hand.
#[tokio::test]
async fn a_paper_says_what_it_is_without_a_model() {
    let ctx = TestContext::new().await;
    let me = Session::admin(&ctx).await;
    let id = me.document("scan.pdf", DECISION).await;
    let uri = format!("/api/knowledge/documents/{id}");
    let state = ctx.state();
    let read = || async { state.db.read_document_names(id, None).await.unwrap() };
    read().await;
    let k = me.knowledge(id).await;
    let of_itself = json!({
        "document_type": "Quyết định", "document_number": "1204/QĐ-UBND",
        "correspondent": "Ủy ban nhân dân tỉnh Sao Mai", "document_date": "2025-05-07",
        "signer": "Nguyễn Văn Bưởi", "summary": "Về việc trồng cây xanh tại các trường học",
        "suggested_name": "Quyết định 1204-QĐ-UBND - Về việc trồng cây xanh tại các trường học.pdf",
        "locked_fields": [],
    });
    for (field, value) in of_itself.as_object().unwrap() {
        assert_eq!(&k["profile"][field], value, "{field}: {k}");
    }
    let named = |kind: &str, name: &str| {
        let entities = k["entities"].as_array().unwrap();
        entities
            .iter()
            .any(|e| e["kind"] == kind && e["name"] == name)
    };
    assert!(named("person", "Nguyễn Văn Bưởi"), "{k}");
    assert!(named("identifier", "1204/QĐ-UBND"), "{k}");

    // A model that takes the day of a cited paper is not believed; what it adds is.
    let server = MockServer::start().await;
    model(&server, "SAO MAI", answer("Trồng cây", &[])).await;
    me.provider(json!({ "base_url": format!("{}/v1", server.uri()) }))
        .await;
    me.analyse(id).await;
    let k = me.knowledge(id).await;
    assert_eq!(k["profile"]["document_date"], "2025-05-07", "{k}");
    assert_eq!(k["profile"]["summary"], "Tóm tắt.");

    // Emptying what was read keeps it empty; emptying one's own entry brings it back.
    let change = |body: Value| me.call("PATCH", &uri, body);
    let (_, k) = change(json!({ "signer": null, "document_number": "7/QĐ" })).await;
    assert_eq!(k["profile"]["signer"], Value::Null, "{k}");
    assert_eq!(k["profile"]["document_number"], "7/QĐ");
    read().await;
    me.analyse(id).await;
    let k = me.knowledge(id).await;
    assert_eq!(k["profile"]["signer"], Value::Null, "{k}");
    assert_eq!(k["profile"]["document_number"], "7/QĐ");
    let (_, k) = change(json!({ "signer": null, "document_number": null })).await;
    assert_eq!(k["profile"]["signer"], "Nguyễn Văn Bưởi", "{k}");
    assert_eq!(k["profile"]["document_number"], "1204/QĐ-UBND");
    assert_eq!(k["profile"]["locked_fields"], json!([]));
}

#[tokio::test]
async fn a_number_on_every_monthly_bill_still_links_them() {
    let ctx = TestContext::new().await;
    let me = Session::admin(&ctx).await;
    let server = MockServer::start().await;
    let entities = [("identifier", "HD-77"), ("person", "An")];
    model(&server, "BILL-TEXT", answer("Hóa đơn", &entities)).await;
    me.provider(json!({ "base_url": format!("{}/v1", server.uri()) }))
        .await;
    let mut last = Uuid::nil();
    for month in 1..=7 {
        last = me.document(&format!("{month}.pdf"), "BILL-TEXT").await;
        me.analyse(last).await;
    }
    let k = me.knowledge(last).await;
    assert_eq!(k["links"].as_array().unwrap().len(), 6, "{k}");
    assert_eq!(
        k["links"][0]["reason"], "HD-77",
        "a name found everywhere is no reason: {k}"
    );
}

#[tokio::test]
async fn hand_made_changes_survive_analysis() {
    let ctx = TestContext::new().await;
    let me = Session::admin(&ctx).await;
    let server = MockServer::start().await;
    model(&server, "TEXT", answer("Tên do máy đặt", &[])).await;
    me.provider(json!({ "base_url": format!("{}/v1", server.uri()), "auto_rename": true }))
        .await;
    let id = me.document("scan.pdf", "TEXT").await;
    let uri = format!("/api/knowledge/documents/{id}");
    me.analyse(id).await;
    let k = me.knowledge(id).await;
    assert_eq!(
        (&k["profile"]["name"], &k["profile"]["source_filename"]),
        (&json!("Tên do máy đặt.pdf"), &json!("scan.pdf"))
    );

    let changes = json!({ "name": "Tên của tôi", "summary": "Của tôi", "correspondent": null,
                          "custom_metadata": { "dự án": "nhà", "tạm": 1 } });
    let (status, k) = me.call("PATCH", &uri, changes).await;
    assert_eq!(status, StatusCode::OK, "{k}");
    assert_eq!(k["profile"]["name"], "Tên của tôi.pdf");
    me.call("PATCH", &uri, json!({ "custom_metadata": { "tạm": null } }))
        .await;
    me.analyse(id).await;
    let k = me.knowledge(id).await;
    assert_eq!(k["profile"]["name"], "Tên của tôi.pdf");
    assert_eq!(k["profile"]["source_filename"], "scan.pdf");
    assert_eq!(k["profile"]["summary"], "Của tôi");
    assert_eq!(
        k["profile"]["correspondent"], "EVN Hà Nội",
        "a cleared field is filled again"
    );
    assert_eq!(k["profile"]["custom_metadata"], json!({ "dự án": "nhà" }));

    let (_, examples) = me
        .call("GET", "/api/knowledge/training-data", Value::Null)
        .await;
    assert_eq!(examples[0]["final"]["summary"], "Của tôi", "{examples}");
    assert_eq!(examples[0]["predicted"]["summary"], "Tóm tắt.");
    for bad in [
        json!({ "name": "///" }),
        json!({ "summary": "x".repeat(20_000) }),
        json!({ "document_date": "hôm nay" }),
    ] {
        let (status, _) = me.call("PATCH", &uri, bad.clone()).await;
        assert!(status.is_client_error(), "{bad}");
    }
}

#[tokio::test]
async fn every_kind_of_provider_is_spoken_to_in_its_own_way() {
    let ctx = TestContext::new().await;
    let me = Session::admin(&ctx).await;
    let server = MockServer::start().await;
    let reply = answer("Mẫu", &[]).to_string();
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .and(body_partial_json(
            json!({ "model": "small", "stream": false, "format": { "type": "object" } }),
        ))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "message": { "content": reply } })),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .and(header("authorization", "Bearer k1"))
        .and(body_partial_json(
            json!({ "response_format": { "type": "json_schema" } }),
        ))
        .respond_with(openai_reply(&answer("Mẫu", &[])))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST")).and(path("/v1/messages")).and(header("authorization", "Bearer k2"))
        .and(body_partial_json(json!({ "output_config": { "format": { "type": "json_schema" } } })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "msg_1", "type": "message", "role": "assistant", "model": "small",
            "content": [{ "type": "text", "text": reply }], "stop_reason": "end_turn", "stop_sequence": null,
            "usage": { "input_tokens": 1, "output_tokens": 1 } })))
        .expect(1).mount(&server).await;
    for (kind, key) in [
        ("ollama", None),
        ("openai_compatible", Some("k1")),
        ("anthropic", Some("k2")),
    ] {
        let saved = me
            .provider(
                json!({ "name": kind, "kind": kind, "base_url": server.uri(), "api_key": key }),
            )
            .await;
        let uri = format!(
            "/api/knowledge/providers/{}/test",
            saved["id"].as_str().unwrap()
        );
        let (status, outcome) = me.call("POST", &uri, Value::Null).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(outcome, json!({ "ok": true, "message": "Mẫu" }), "{kind}");
    }
    let (_, all) = me
        .call("GET", "/api/knowledge/providers", Value::Null)
        .await;
    let active = all
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["is_active"] == true)
        .count();
    assert_eq!(active, 1, "{all}");
}

#[tokio::test]
async fn failures_wait_retry_or_stop() {
    let ctx = TestContext::new().await;
    let me = Session::admin(&ctx).await;
    let server = MockServer::start().await;
    let respond = |marker: &'static str, r: ResponseTemplate| {
        Mock::given(wiremock::matchers::body_string_contains(marker))
            .respond_with(r)
            .mount(&server)
    };
    respond(
        "FULL",
        ResponseTemplate::new(429).insert_header("retry-after", "90"),
    )
    .await;
    respond("BUSY", ResponseTemplate::new(503)).await;
    respond("CRASH", ResponseTemplate::new(500)).await;
    respond("KEYLESS", ResponseTemplate::new(401)).await;
    respond(
        "GARBLED",
        ResponseTemplate::new(200)
            .set_body_json(json!({ "choices": [{ "message": { "content": "sorry" } }] })),
    )
    .await;
    me.provider(json!({ "base_url": server.uri() })).await;
    let db = &ctx.state().db;
    let state = |id: Uuid| async move {
        sqlx::query_as::<_, (String, i32)>(
            "SELECT status, attempts FROM ai_jobs WHERE document_id = $1",
        )
        .bind(id)
        .fetch_one(&db.pool)
        .await
        .unwrap()
    };
    let crash = me.document("d.pdf", "CRASH").await;
    me.analyse(crash).await;
    let keyless = me.document("b.pdf", "KEYLESS").await;
    me.analyse(keyless).await;
    let garbled = me.document("c.pdf", "GARBLED").await;
    me.analyse(garbled).await;
    assert_eq!(
        state(crash).await,
        ("pending".into(), 1),
        "what makes the provider fail lets the others go first"
    );
    assert_eq!(state(keyless).await, ("failed".into(), 1));
    assert_eq!(state(garbled).await, ("pending".into(), 1));
    assert_eq!(
        worker::drain_once(db).await.unwrap(),
        Drained::Idle,
        "nothing is due yet"
    );
    for _ in 0..2 {
        sqlx::query("UPDATE ai_jobs SET run_after = NOW() WHERE document_id = $1")
            .bind(garbled)
            .execute(&db.pool)
            .await
            .unwrap();
        worker::drain_once(db).await.unwrap();
    }
    assert_eq!(state(garbled).await, ("failed".into(), 3));
    assert!(me.knowledge(keyless).await["profile"]["analysis_error"]
        .as_str()
        .unwrap()
        .contains("401"));

    // A provider that takes no requests costs no attempt, however long that lasts.
    for (text, asked) in [
        ("BUSY", None),
        ("FULL", Some(std::time::Duration::from_secs(90))),
    ] {
        let id = me.document(text, text).await;
        assert_eq!(me.come_to(id).await, Drained::Unavailable(asked));
        assert_eq!(state(id).await, ("pending".into(), 0));
        sqlx::query("DELETE FROM ai_jobs WHERE document_id = $1")
            .bind(id)
            .execute(&db.pool)
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn a_label_taken_off_by_hand_stays_off() {
    let ctx = TestContext::new().await;
    let me = Session::admin(&ctx).await;
    let server = MockServer::start().await;
    model(&server, "TEXT", answer("Hoá đơn", &[])).await;
    me.provider(json!({ "base_url": format!("{}/v1", server.uri()), "create_labels": true }))
        .await;
    let id = me.document("scan.pdf", "TEXT").await;
    me.analyse(id).await;
    let uri = format!("/api/labels/documents/{id}");
    let labels = || async { me.call("GET", &uri, Value::Null).await.1 };
    let given = labels().await;
    let count = given.as_array().unwrap().len();
    assert!(count > 0, "{given}");
    let gone = given[0]["id"].as_str().unwrap();
    let (status, answer) = me
        .call("DELETE", &format!("{uri}/labels/{gone}"), Value::Null)
        .await;
    assert!(status.is_success(), "{status} {answer}");
    me.analyse(id).await;
    assert_eq!(labels().await.as_array().unwrap().len(), count - 1);

    // Put back by hand, it is an ordinary label again.
    let (status, answer) = me
        .call("POST", &format!("{uri}/labels/{gone}"), Value::Null)
        .await;
    assert!(status.is_success(), "{status} {answer}");
    let removals: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM document_label_removals")
        .fetch_one(&ctx.state().db.pool)
        .await
        .unwrap();
    assert_eq!(removals, 0);
}

#[tokio::test]
async fn providers_are_for_admins_and_keep_their_keys() {
    let ctx = TestContext::new().await;
    let admin = Session::admin(&ctx).await;
    let user = Session::user(&ctx).await;
    let saved = admin
        .provider(json!({ "api_key": "sk-secret", "base_url": "http://127.0.0.1:9" }))
        .await;
    assert_eq!(saved["has_api_key"], true);
    assert!(!saved.to_string().contains("sk-secret"));
    let uri = format!("/api/knowledge/providers/{}", saved["id"].as_str().unwrap());
    for (method, uri) in [
        ("GET", "/api/knowledge/providers"),
        ("POST", "/api/knowledge/providers"),
        ("PUT", &uri),
        ("DELETE", &uri),
    ] {
        let (status, _) = user
            .call(
                method,
                uri,
                json!({ "name": "x", "kind": "ollama", "model": "m" }),
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
    }
    let mut settings = json!({ "name": "Test", "kind": "openai_compatible", "model": "m2", "base_url": "http://127.0.0.1:9" });
    let (_, kept) = admin.call("PUT", &uri, settings.clone()).await;
    assert_eq!(kept["has_api_key"], true, "{kept}");
    settings["base_url"] = json!("http://127.0.0.1:10");
    let (_, moved) = admin.call("PUT", &uri, settings).await;
    assert_eq!(
        moved["has_api_key"], false,
        "a stored key is not sent to a new address"
    );
    for bad in [
        json!({ "name": "y", "kind": "ollama", "model": "m", "base_url": "http://169.254.169.254" }),
        json!({ "name": "y", "kind": "ollama", "model": " " }),
        json!({ "name": "y", "kind": "ollama", "model": "m", "concurrency": 99 }),
    ] {
        let (status, _) = admin
            .call("POST", "/api/knowledge/providers", bad.clone())
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
    }
}

#[tokio::test]
async fn documents_of_others_are_out_of_reach() {
    let ctx = TestContext::new().await;
    let alice = Session::user(&ctx).await;
    let bob = Session::user(&ctx).await;
    let hers = alice.document("a.pdf", "x").await;
    let his = bob.document("b.pdf", "x").await;
    let base = format!("/api/knowledge/documents/{hers}");
    for (method, uri, body) in [
        ("GET", base.clone(), Value::Null),
        ("PATCH", base, json!({ "name": "x" })),
        (
            "POST",
            format!("/api/knowledge/documents/{hers}/links"),
            json!({ "target_id": his }),
        ),
        (
            "POST",
            format!("/api/knowledge/documents/{his}/links"),
            json!({ "target_id": hers }),
        ),
    ] {
        let (status, _) = bob.call(method, &uri, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}");
    }
    let result = ctx
        .mcp_call_tool(
            &bob.token,
            "get_document_knowledge",
            json!({ "document_id": hers }),
        )
        .await;
    assert_eq!(result["isError"], json!(true));
}

#[tokio::test]
async fn an_agent_can_describe_and_link_documents() {
    let ctx = TestContext::new().await;
    let me = Session::user(&ctx).await;
    let a = me.document("a.pdf", "x").await;
    let b = me.document("b.pdf", "x").await;
    let set = json!({ "document_id": a, "name": "Hợp đồng thuê nhà", "document_type": "contract", "document_date": "2026-01-02",
                      "document_number": "12/HĐ", "signer": "Lê Thị Na" });
    let updated = ctx
        .mcp_call_tool(&me.token, "update_document_metadata", set)
        .await;
    assert_eq!(
        updated["structuredContent"]["profile"]["name"], "Hợp đồng thuê nhà.pdf",
        "{updated}"
    );
    let told = updated["content"][0]["text"].as_str().unwrap();
    assert!(
        told.contains("Number: 12/HĐ") && told.contains("Signed by: Lê Thị Na"),
        "{told}"
    );
    ctx.mcp_call_tool(
        &me.token,
        "link_documents",
        json!({ "document_id": a, "target_id": b, "reason": "phụ lục" }),
    )
    .await;
    let seen = ctx
        .mcp_call_tool(
            &me.token,
            "get_document_knowledge",
            json!({ "document_id": b }),
        )
        .await;
    let link = &seen["structuredContent"]["links"][0];
    assert_eq!(
        link["document_id"],
        json!(a),
        "links show on both ends: {seen}"
    );
    ctx.mcp_call_tool(
        &me.token,
        "unlink_documents",
        json!({ "link_id": link["id"] }),
    )
    .await;
    assert_eq!(me.knowledge(a).await["links"], json!([]));
    let off = ctx
        .mcp_call_tool(&me.token, "analyze_document", json!({ "document_id": a }))
        .await;
    assert_eq!(off["isError"], json!(true), "no provider is active");
}

#[tokio::test]
async fn search_ignores_vietnamese_accents() {
    let ctx = TestContext::new().await;
    let me = Session::user(&ctx).await;
    let id = me
        .document("scan.pdf", "Hóa đơn tiền điện tháng ba tại Đà Nẵng")
        .await;
    for query in ["hoa%20don", "h%C3%B3a%20%C4%91%C6%A1n", "da%20nang", "DIEN"] {
        let uri = format!("/api/search/enhanced?query={query}");
        let (status, found) = me.call("GET", &uri, Value::Null).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(found["documents"][0]["id"], json!(id), "{query}: {found}");
    }
}
