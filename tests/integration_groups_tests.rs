//! `/api/groups` and the group tools: a tree of shortcuts that never touches the documents.

use axum::http::StatusCode;
use serde_json::{json, Value};
use tower::util::ServiceExt;
use uuid::Uuid;

use readur::test_utils::{document_helpers, TestContext};

async fn user(ctx: &TestContext) -> (Uuid, String) {
    let auth = ctx.auth_helper();
    let user = auth.create_test_user().await;
    let token = auth.login_user(&user.username, &user.password).await;
    (user.user_response.id, token)
}

async fn call(
    ctx: &TestContext,
    token: &str,
    method: &str,
    uri: &str,
    body: Value,
) -> (StatusCode, Value) {
    let request = axum::http::Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(axum::body::Body::from(body.to_string()))
        .unwrap();
    let response = ctx.app().clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn document(ctx: &TestContext, owner: Uuid) -> Uuid {
    let mut doc = document_helpers::create_test_document(owner);
    doc.file_hash = Some(Uuid::new_v4().simple().to_string());
    ctx.state().db.create_document(doc).await.unwrap().id
}

async fn create(ctx: &TestContext, token: &str, name: &str, parent: Option<&str>) -> String {
    let body = json!({ "name": name, "parent_id": parent });
    let (status, group) = call(ctx, token, "POST", "/api/groups", body).await;
    assert_eq!(status, StatusCode::CREATED, "{group}");
    group["id"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn groups_form_a_tree_without_loops_or_twins() {
    let ctx = TestContext::new().await;
    let (_, token) = user(&ctx).await;
    let home = create(&ctx, &token, "Nhà", None).await;
    let bills = create(&ctx, &token, "Hóa đơn", Some(&home)).await;
    let year = create(&ctx, &token, "2026", Some(&bills)).await;

    let (status, _) = call(
        &ctx,
        &token,
        "POST",
        "/api/groups",
        json!({ "name": "nhà" }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "sibling names ignore case");
    create(&ctx, &token, "Nhà", Some(&home)).await;

    for parent in [&home, &bills, &year] {
        let uri = format!("/api/groups/{home}");
        let (status, _) = call(&ctx, &token, "PUT", &uri, json!({ "parent_id": parent })).await;
        assert_eq!(
            status,
            StatusCode::BAD_REQUEST,
            "moved into its own subtree"
        );
    }
    let uri = format!("/api/groups/{year}");
    let (status, moved) = call(
        &ctx,
        &token,
        "PUT",
        &uri,
        json!({ "name": "Năm 2026", "parent_id": null }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{moved}");
    assert_eq!(moved["name"], "Năm 2026");
    assert_eq!(moved["parent_id"], Value::Null);
    let (_, renamed) = call(
        &ctx,
        &token,
        "PUT",
        &format!("/api/groups/{bills}"),
        json!({ "name": "Bills" }),
    )
    .await;
    assert_eq!(renamed["parent_id"], json!(home), "a rename does not move");

    for name in ["", "  ", "a\nb", &"x".repeat(300)] {
        let (status, _) = call(&ctx, &token, "POST", "/api/groups", json!({ "name": name })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{name:?}");
    }
}

#[tokio::test]
async fn a_document_is_in_many_groups_and_outlives_them() {
    let ctx = TestContext::new().await;
    let (owner, token) = user(&ctx).await;
    let doc = document(&ctx, owner).await;
    let other = document(&ctx, owner).await;
    let a = create(&ctx, &token, "A", None).await;
    let b = create(&ctx, &token, "B", None).await;
    let nested = create(&ctx, &token, "Nested", Some(&a)).await;
    for group in [&a, &a, &b, &nested] {
        let uri = format!("/api/groups/{group}/documents");
        let (status, _) = call(&ctx, &token, "POST", &uri, json!({ "document_ids": [doc] })).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
    let (_, groups) = call(&ctx, &token, "GET", "/api/groups", Value::Null).await;
    let counts: Vec<i64> = groups
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["document_count"].as_i64().unwrap())
        .collect();
    assert_eq!(counts, [1, 1, 1]);

    for uri in [
        format!("/api/documents?group_ids={a}"),
        format!("/api/search/enhanced?query=&group_ids={a}"),
        format!("/api/search?query=&group_ids={a},{b}"),
    ] {
        let (status, found) = call(&ctx, &token, "GET", &uri, Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{uri}: {found}");
        let ids: Vec<&Value> = found["documents"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| &d["id"])
            .collect();
        assert_eq!(ids, [&json!(doc)], "{uri} (not {other})");
    }

    let (status, _) = call(
        &ctx,
        &token,
        "DELETE",
        &format!("/api/groups/{b}/documents/{doc}"),
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(
        &ctx,
        &token,
        "DELETE",
        &format!("/api/groups/{b}/documents/{doc}"),
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(
        &ctx,
        &token,
        "DELETE",
        &format!("/api/groups/{a}"),
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, groups) = call(&ctx, &token, "GET", "/api/groups", Value::Null).await;
    assert_eq!(
        groups.as_array().unwrap().len(),
        1,
        "nested groups go too: {groups}"
    );
    let (status, _) = call(
        &ctx,
        &token,
        "GET",
        &format!("/api/documents/{doc}"),
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "the document stays");
}

#[tokio::test]
async fn groups_and_documents_of_others_are_out_of_reach() {
    let ctx = TestContext::new().await;
    let (alice, alice_token) = user(&ctx).await;
    let (_, bob_token) = user(&ctx).await;
    let secret = document(&ctx, alice).await;
    let hers = create(&ctx, &alice_token, "Private", None).await;
    let his = create(&ctx, &bob_token, "Bob", None).await;
    let add = json!({ "document_ids": [secret] });
    call(
        &ctx,
        &alice_token,
        "POST",
        &format!("/api/groups/{hers}/documents"),
        add.clone(),
    )
    .await;

    for (method, uri, body) in [
        ("PUT", format!("/api/groups/{hers}"), json!({ "name": "x" })),
        ("DELETE", format!("/api/groups/{hers}"), Value::Null),
        ("POST", format!("/api/groups/{hers}/documents"), add.clone()),
        (
            "DELETE",
            format!("/api/groups/{hers}/documents/{secret}"),
            Value::Null,
        ),
    ] {
        let (status, _) = call(&ctx, &bob_token, method, &uri, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}");
    }
    let nested = json!({ "name": "x", "parent_id": hers });
    let (status, _) = call(&ctx, &bob_token, "POST", "/api/groups", nested).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    call(
        &ctx,
        &bob_token,
        "POST",
        &format!("/api/groups/{his}/documents"),
        add,
    )
    .await;
    let (_, groups) = call(&ctx, &bob_token, "GET", "/api/groups", Value::Null).await;
    assert_eq!(
        groups[0]["document_count"], 0,
        "her document was not added: {groups}"
    );
    let (_, found) = call(
        &ctx,
        &bob_token,
        "GET",
        &format!("/api/documents?group_ids={hers}"),
        Value::Null,
    )
    .await;
    assert_eq!(found["documents"], json!([]));
}

#[tokio::test]
async fn an_agent_can_file_documents() {
    let ctx = TestContext::new().await;
    let (owner, token) = user(&ctx).await;
    let doc = document(&ctx, owner).await;
    let made = ctx
        .mcp_call_tool(&token, "create_group", json!({ "name": "Thuế" }))
        .await;
    let id = made["structuredContent"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let added = ctx
        .mcp_call_tool(
            &token,
            "add_documents_to_group",
            json!({ "group_id": id, "document_ids": [doc, Uuid::new_v4()] }),
        )
        .await;
    assert_eq!(added["structuredContent"]["added"], 1);
    let listed = ctx.mcp_call_tool(&token, "list_groups", json!({})).await;
    assert!(
        listed["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Thuế (1 documents"),
        "{listed}"
    );
    let found = ctx
        .mcp_call_tool(
            &token,
            "enhanced_search",
            json!({ "query": "", "group_ids": [id] }),
        )
        .await;
    assert!(found.to_string().contains(&doc.to_string()), "{found}");
    let twin = ctx
        .mcp_call_tool(&token, "create_group", json!({ "name": "thuế" }))
        .await;
    assert_eq!(twin["isError"], json!(true));
}
