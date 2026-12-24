//! Syncing from servers whose folders' ETags say nothing about what lies
//! deeper, as Apache's: new and overwritten files are found at any depth, and
//! folders where nothing changed are left alone.

use readur::{
    models::{CreateSource, CreateUser, SourceType, UserRole},
    services::webdav::{
        RetryConfig, SmartSyncOutcome, SmartSyncService, WebDAVConfig, WebDAVService,
    },
    test_utils::TestContext,
};
use uuid::Uuid;
use wiremock::{
    matchers::{method, path},
    Mock, MockServer, ResponseTemplate,
};

fn service(server: &MockServer) -> WebDAVService {
    let config = WebDAVConfig {
        server_url: server.uri(),
        username: "testuser".to_string(),
        password: "testpass".to_string(),
        watch_folders: vec!["/Documents".to_string()],
        file_extensions: vec![],
        timeout_seconds: 5,
        server_type: Some("generic".to_string()),
    };
    let retry = RetryConfig {
        max_retries: 0,
        ..RetryConfig::default()
    };
    WebDAVService::new_with_retry(config, retry).expect("service")
}

/// One folder's listing: every folder has the same ETag all the time.
async fn mount(server: &MockServer, folder: &str, folders: &[&str], files: &[(&str, &str)]) {
    let entry = |href: String, etag: &str, kind: &str| {
        format!(
            r#"<d:response><d:href>{href}</d:href><d:propstat><d:prop>
            <d:getlastmodified>Tue, 29 Jul 2025 01:34:17 GMT</d:getlastmodified>
            <d:getetag>"{etag}"</d:getetag><d:resourcetype>{kind}</d:resourcetype>
            <d:getcontentlength>10</d:getcontentlength>
            </d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>"#
        )
    };
    let collection = "<d:collection/>";
    let mut entries = vec![entry(format!("{folder}/"), "same", collection)];
    let subfolders = folders.iter();
    entries.extend(subfolders.map(|name| entry(format!("{folder}/{name}/"), "same", collection)));
    entries.extend(
        files
            .iter()
            .map(|(name, etag)| entry(format!("{folder}/{name}"), etag, "")),
    );
    let body = format!(
        r#"<?xml version="1.0"?><d:multistatus xmlns:d="DAV:">{}</d:multistatus>"#,
        entries.join("")
    );
    for path_of_folder in [folder.to_string(), format!("{folder}/")] {
        Mock::given(method("PROPFIND"))
            .and(path(path_of_folder))
            .respond_with(ResponseTemplate::new(207).set_body_string(body.clone()))
            .mount(server)
            .await;
    }
}

async fn mount_tree(server: &MockServer, root: &[(&str, &str)], deep: &[(&str, &str)]) {
    server.reset().await;
    mount(server, "/Documents", &["Sub"], root).await;
    mount(server, "/Documents/Sub", &["Deep"], &[("sub.pdf", "s1")]).await;
    mount(server, "/Documents/Sub/Deep", &[], deep).await;
}

async fn create_user(ctx: &TestContext) -> Uuid {
    let user = CreateUser {
        username: "plain-server".to_string(),
        email: "plain-server@example.com".to_string(),
        password: "password123".to_string(),
        role: Some(UserRole::User),
    };
    ctx.state.db.create_user(user).await.unwrap().id
}

/// Syncs as the pipeline does when every file could be processed, and returns
/// the names of the files it would look at.
async fn sync(ctx: &TestContext, user_id: Uuid, server: &MockServer) -> Vec<String> {
    sync_failing(ctx, user_id, server, &[]).await
}

/// The same when the files `failed` could not be processed.
async fn sync_failing(
    ctx: &TestContext,
    user_id: Uuid,
    server: &MockServer,
    failed: &[String],
) -> Vec<String> {
    let mut outcome: SmartSyncOutcome = SmartSyncService::new(ctx.state.clone())
        .evaluate_and_sync_detailed(user_id, None, &service(server), "/Documents", None)
        .await
        .unwrap();
    outcome.directory_commit.exclude_failures(failed, &[]);
    outcome
        .directory_commit
        .commit(&ctx.state.db)
        .await
        .unwrap();
    let mut names: Vec<String> = outcome.files.into_iter().map(|file| file.name).collect();
    names.sort();
    names
}

#[tokio::test]
async fn changes_are_found_at_any_depth_and_only_there() {
    let ctx = TestContext::new().await;
    let server = MockServer::start().await;
    let user_id = create_user(&ctx).await;

    let (root, deep) = ([("root.pdf", "r1")], [("deep.pdf", "d1")]);
    mount_tree(&server, &root, &deep).await;
    let everything = ["deep.pdf", "root.pdf", "sub.pdf"];
    assert_eq!(sync(&ctx, user_id, &server).await, everything);
    assert!(sync(&ctx, user_id, &server).await.is_empty());

    // A file added two folders down
    let deep = [("deep.pdf", "d1"), ("new.pdf", "n1")];
    mount_tree(&server, &root, &deep).await;
    assert_eq!(sync(&ctx, user_id, &server).await, ["deep.pdf", "new.pdf"]);
    assert!(sync(&ctx, user_id, &server).await.is_empty());

    // A file overwritten in place; it stays due until it could be processed
    mount_tree(&server, &[("root.pdf", "r2")], &deep).await;
    let failed = ["/Documents/root.pdf".to_string()];
    let due = sync_failing(&ctx, user_id, &server, &failed).await;
    assert_eq!(due, ["root.pdf"]);
    assert_eq!(sync(&ctx, user_id, &server).await, ["root.pdf"]);
    assert!(sync(&ctx, user_id, &server).await.is_empty());

    // A folder that is gone is forgotten
    server.reset().await;
    mount(&server, "/Documents", &[], &[("root.pdf", "r2")]).await;
    assert!(sync(&ctx, user_id, &server).await.is_empty());
    let known = ctx.state.db.list_webdav_directories(user_id).await.unwrap();
    assert_eq!(known.len(), 1, "{known:?}");
}

/// Folders without changes may hold files of a type added since.
#[tokio::test]
async fn adding_a_file_type_makes_the_next_sync_list_everything() {
    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };
    use tower::ServiceExt;

    let ctx = TestContext::new().await;
    let server = MockServer::start().await;
    mount_tree(&server, &[("root.pdf", "r1")], &[]).await;
    let auth = ctx.auth_helper();
    let user = auth.create_test_user().await;
    let user_id = user.user_response.id;
    let token = auth.login_user(&user.username, &user.password).await;
    let config = |types: &[&str]| {
        serde_json::json!({
            "server_url": "https://dav.example.com", "username": "u", "password": "p",
            "watch_folders": ["/Documents"], "file_extensions": types, "auto_sync": false,
            "sync_interval_minutes": 60, "server_type": "generic"
        })
    };
    let source = CreateSource {
        name: "plain".into(),
        source_type: SourceType::WebDAV,
        enabled: Some(true),
        config: config(&["pdf"]),
    };
    let source = ctx.state.db.create_source(user_id, &source).await.unwrap();

    let update = |types: &'static [&'static str]| {
        let request = Request::put(format!("/api/sources/{}", source.id))
            .header("Authorization", format!("Bearer {token}"))
            .header("Content-Type", "application/json")
            .body(Body::from(
                serde_json::json!({ "config": config(types) }).to_string(),
            ))
            .unwrap();
        let app = ctx.app().clone();
        async move { app.oneshot(request).await.unwrap().status() }
    };
    assert!(!sync(&ctx, user_id, &server).await.is_empty());
    // The same types, or fewer, change nothing
    assert_eq!(update(&["PDF"]).await, StatusCode::OK);
    assert!(sync(&ctx, user_id, &server).await.is_empty());
    assert_eq!(update(&["pdf", "docx"]).await, StatusCode::OK);
    assert!(!sync(&ctx, user_id, &server).await.is_empty());
}
