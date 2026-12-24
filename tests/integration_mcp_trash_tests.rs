//! MCP tools for the trash and the library check.

use serde_json::{json, Value};
use uuid::Uuid;

use readur::models::Document;
use readur::test_utils::{document_helpers, TestConfigBuilder, TestContext};

/// A logged-in user: (id, token).
async fn login(ctx: &TestContext) -> (Uuid, String) {
    let auth = ctx.auth_helper();
    let user = auth.create_test_user().await;
    let token = auth.login_user(&user.username, &user.password).await;
    (user.user_response.id, token)
}

async fn insert(ctx: &TestContext, document: Document) -> Document {
    ctx.state()
        .db
        .create_document(document)
        .await
        .expect("failed to insert document")
}

fn assert_ok(result: &Value) {
    assert_eq!(result["isError"], json!(false), "tool failed: {result}");
}

fn assert_tool_error(result: &Value) {
    assert_eq!(
        result["isError"],
        json!(true),
        "expected a tool error: {result}"
    );
}

#[tokio::test]
async fn only_an_admin_starts_a_library_check_and_everyone_sees_their_findings() {
    let ctx = TestContext::new().await;
    let (alice, token) = login(&ctx).await;
    let doc = insert(&ctx, document_helpers::create_test_document(alice)).await;
    assert_tool_error(&ctx.mcp_call_tool(&token, "check_library", json!({})).await);

    // The document of the test has no file.
    let state = ctx.state();
    let run = state.db.begin_library_check(false).await.unwrap().unwrap();
    readur::services::library_check::perform(state, &run).await;
    let kind = json!({ "kind": "missing" });
    let found = ctx.mcp_call_tool(&token, "get_library_check", kind).await;
    assert_ok(&found);
    assert!(found.to_string().contains(&doc.id.to_string()), "{found}");
    let (_, bob) = login(&ctx).await;
    let foreign = ctx
        .mcp_call_tool(&bob, "get_library_check", json!({}))
        .await;
    assert!(!foreign.to_string().contains(&doc.id.to_string()));
}

#[tokio::test]
async fn a_deleted_document_can_be_restored_and_purged_when_allowed() {
    let ctx =
        TestContext::with_config(TestConfigBuilder::default().with_mcp_allow_delete(true)).await;
    let (alice, token) = login(&ctx).await;
    let (_, bob_token) = login(&ctx).await;
    let doc = insert(&ctx, document_helpers::create_test_document(alice)).await;
    let id = json!({ "id": doc.id });
    let found = || async {
        let role = readur::models::UserRole::User;
        let found = ctx.state().db.get_document_by_id(doc.id, alice, role).await;
        found.unwrap().is_some()
    };

    assert_tool_error(
        &ctx.mcp_call_tool(&bob_token, "delete_document", id.clone())
            .await,
    );
    assert_ok(
        &ctx.mcp_call_tool(&token, "delete_document", id.clone())
            .await,
    );
    assert!(!found().await);
    assert_tool_error(
        &ctx.mcp_call_tool(&token, "delete_document", id.clone())
            .await,
    );

    let listed = ctx.mcp_call_tool(&token, "list_trash", json!({})).await;
    assert!(listed.to_string().contains(&doc.id.to_string()), "{listed}");
    let foreign = ctx.mcp_call_tool(&bob_token, "list_trash", json!({})).await;
    assert!(!foreign.to_string().contains(&doc.id.to_string()));
    assert_tool_error(
        &ctx.mcp_call_tool(&bob_token, "restore_document", id.clone())
            .await,
    );
    assert_ok(
        &ctx.mcp_call_tool(&token, "restore_document", id.clone())
            .await,
    );
    assert!(found().await);

    assert_ok(
        &ctx.mcp_call_tool(&token, "delete_document", id.clone())
            .await,
    );
    let ids = json!({ "ids": [doc.id] });
    assert_ok(&ctx.mcp_call_tool(&token, "purge_trash", ids).await);
    assert_tool_error(&ctx.mcp_call_tool(&token, "restore_document", id).await);
}
