//! Mailboxes as a source, against a small mail server of our own.

use std::sync::Arc;

use axum::http::StatusCode;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use readur::models::Source;
use readur::scheduling::source_sync::{SourceSyncService, SyncOutcome};
use readur::services::webdav::SyncProgress;

#[path = "support/imap_server.rs"]
mod imap_server;
#[path = "support/photo_library.rs"]
mod photo_library;
use imap_server::*;
use photo_library::*;

const CRLF: &str = "\r\n";

/// A message with these files; each holds its own name and the ID, so that no two are alike.
fn mail(id: &str, from: &str, subject: &str, files: &[&str]) -> String {
    let mut raw = format!(
        "From: {from}\nTo: an@example.com\nSubject: {subject}\nMessage-ID: <{id}@example.com>\nDate: Tue, 01 Dec 2026 09:30:00 +0700\nMIME-Version: 1.0\nContent-Type: multipart/mixed; boundary=\"b1\"\n\n--b1\nContent-Type: text/plain\n\nXin chao\n"
    );
    for name in files {
        raw += &format!(
            "--b1\nContent-Type: application/octet-stream\nContent-Disposition: attachment; filename=\"{name}\"\n\n{name} of {id}\n"
        );
    }
    raw += "--b1--\n";
    raw.replace('\n', CRLF)
}

fn invoice(id: &str) -> String {
    mail(
        id,
        "Dien luc <hoadon@evn.example.com>",
        "Hoa don",
        &["hd.pdf"],
    )
}

struct Setup {
    library: Library,
    server: ImapServer,
    source: Uuid,
}

fn config_for(server: &ImapServer, changes: Value) -> Value {
    let mut config = json!({
        "host": "localhost",
        "port": server.port,
        "encryption": "none",
        "username": USER,
        "password": PASSWORD,
    });
    for (key, value) in changes.as_object().unwrap() {
        config[key] = value.clone();
    }
    config
}

impl Setup {
    async fn new(changes: Value) -> Self {
        Self::with_security(Security::None, changes).await
    }

    async fn with_security(security: Security, changes: Value) -> Self {
        let library = Library::new().await;
        let server = ImapServer::start(security).await;
        let created = library
            .ok(
                "POST",
                "/api/sources",
                json!({ "name": "Mail", "source_type": "email", "config": config_for(&server, changes) }),
            )
            .await;
        Self {
            source: text(&created["id"]).parse().unwrap(),
            library,
            server,
        }
    }

    async fn configure(&self, changes: Value) {
        let mut config = config_for(&self.server, changes);
        config.as_object_mut().unwrap().remove("password");
        let uri = format!("/api/sources/{}", self.source);
        self.library
            .ok("PUT", &uri, json!({ "config": config }))
            .await;
    }

    async fn stored(&self) -> Source {
        let db = &self.library.ctx.state().db;
        db.get_source_by_id(self.source).await.unwrap().unwrap()
    }

    async fn sync(&self) -> SyncOutcome {
        self.try_sync().await.expect("the sync runs")
    }

    async fn try_sync(&self) -> anyhow::Result<SyncOutcome> {
        let service = SourceSyncService::new(self.library.ctx.state().clone());
        service.sync_source(&self.stored().await, false).await
    }

    /// The names of all documents, sorted.
    async fn documents(&self) -> Vec<String> {
        let db = &self.library.ctx.state().db;
        sqlx::query_scalar(
            "SELECT original_filename FROM documents WHERE source_id = $1 ORDER BY 1",
        )
        .bind(self.source)
        .fetch_all(&db.pool)
        .await
        .unwrap()
    }

    /// Lets messages that failed be tried again at once.
    async fn wait_out_the_pause(&self) {
        let db = &self.library.ctx.state().db;
        sqlx::query("UPDATE source_scan_failures SET next_retry_at = NOW() - INTERVAL '1 second'")
            .execute(&db.pool)
            .await
            .unwrap();
    }
}

fn counts(outcome: &SyncOutcome) -> (usize, usize, usize) {
    (outcome.processed, outcome.skipped, outcome.failed)
}

#[tokio::test]
async fn attachments_become_documents_that_know_their_message() {
    let setup = Setup::new(json!({})).await;
    setup.server.deliver(
        "INBOX",
        mail(
            "a",
            "=?UTF-8?B?xJBp4buHbiBs4buxYw==?= <hoadon@evn.example.com>",
            "=?UTF-8?Q?H=C3=B3a_=C4=91=C6=A1n?= 12",
            &["HD 1.pdf", "HD 1.xml", "virus.exe", "archive.zip"],
        ),
        1,
    );
    assert_eq!(counts(&setup.sync().await), (2, 0, 0));
    assert_eq!(setup.documents().await, ["HD 1.pdf", "HD 1.xml"]);

    let (path, metadata, modified): (String, Value, chrono::DateTime<chrono::Utc>) =
        sqlx::query_as(
            "SELECT source_path, source_metadata, original_modified_at FROM documents WHERE original_filename = 'HD 1.pdf'",
        )
        .fetch_one(&setup.library.ctx.state().db.pool)
        .await
        .unwrap();
    assert_eq!(path, "INBOX/2026-12-01 Hóa đơn 12/HD 1.pdf");
    assert_eq!(metadata["email_sender"], "Điện lực");
    assert_eq!(metadata["email_address"], "hoadon@evn.example.com");
    assert_eq!(metadata["email_subject"], "Hóa đơn 12");
    assert_eq!(metadata["email_message_id"], "a@example.com");
    assert_eq!(modified.to_rfc3339(), "2026-12-01T02:30:00+00:00");

    let size: i64 = sqlx::query_scalar("SELECT SUM(file_size)::bigint FROM documents")
        .fetch_one(&setup.library.ctx.state().db.pool)
        .await
        .unwrap();
    assert_eq!(setup.stored().await.total_size_bytes, size);

    // Looking changed nothing, and the second run downloads nothing.
    let downloads = setup.server.mail().count("BODY.PEEK[])");
    assert_eq!(counts(&setup.sync().await), (0, 0, 0));
    assert_eq!(setup.stored().await.total_size_bytes, size);
    let mail = setup.server.mail();
    assert_eq!(mail.count("BODY.PEEK[])"), downloads);
    assert_eq!(mail.count("SELECT"), 0);
    assert!(!mail.folders[0].messages[0].is_read);
}

#[tokio::test]
async fn only_what_was_asked_for_is_taken() {
    let setup = Setup::new(json!({
        "from_contains": ["evn"],
        "subject_contains": ["hoá đơn"],
        "file_patterns": ["*.pdf"],
        "exclude_patterns": ["nhap*"],
    }))
    .await;
    setup.server.deliver(
        "INBOX",
        mail(
            "a",
            "x@evn.example.com",
            "Hoa don 1",
            &["1.pdf", "1.xml", "nhap.pdf"],
        ),
        1,
    );
    setup.server.deliver(
        "INBOX",
        mail("b", "x@shop.example.com", "Hoa don 2", &["2.pdf"]),
        1,
    );
    setup.server.deliver(
        "INBOX",
        mail("c", "x@evn.example.com", "Khao sat", &["3.pdf"]),
        1,
    );
    setup.sync().await;
    assert_eq!(setup.documents().await, ["1.pdf"]);
    assert_eq!(setup.server.mail().count("BODY.PEEK[])"), 1);

    // Another filter looks at the same messages again.
    setup.configure(json!({ "from_contains": ["shop"] })).await;
    assert_eq!(counts(&setup.sync().await), (1, 0, 0));
    assert_eq!(setup.documents().await, ["1.pdf", "2.pdf"]);
}

#[tokio::test]
async fn the_first_sync_looks_back_only_so_far() {
    let setup = Setup::new(json!({ "max_age_days": 30 })).await;
    setup.server.deliver("INBOX", invoice("old"), 40);
    setup.server.deliver("INBOX", invoice("new"), 20);
    assert_eq!(counts(&setup.sync().await), (1, 0, 0));

    // The first day stays where it was, also when the server was off for long.
    sqlx::query("UPDATE email_folders SET first_day = first_day - 15")
        .execute(&setup.library.ctx.state().db.pool)
        .await
        .unwrap();
    assert_eq!(counts(&setup.sync().await), (1, 0, 0));

    setup.server.deliver("INBOX", invoice("ancient"), 4000);
    assert_eq!(counts(&setup.sync().await), (0, 0, 0));
    setup.configure(json!({ "max_age_days": 0 })).await;
    assert_eq!(counts(&setup.sync().await), (1, 2, 0));
}

#[tokio::test]
async fn a_file_the_library_has_or_ignores_is_not_added() {
    let setup = Setup::new(json!({})).await;
    setup.server.deliver("INBOX", invoice("a"), 1);
    setup.sync().await;
    let copy = invoice("a").replace("<a@", "<b@").replace("Hoa don", "Fwd");
    setup.server.deliver("INBOX", copy, 1);
    assert_eq!(counts(&setup.sync().await), (0, 1, 0));

    let id: Uuid = sqlx::query_scalar("SELECT id FROM documents")
        .fetch_one(&setup.library.ctx.state().db.pool)
        .await
        .unwrap();
    setup
        .library
        .call("DELETE", &format!("/api/documents/{id}"), Value::Null)
        .await;
    let copy = invoice("a")
        .replace("<a@", "<c@")
        .replace("Hoa don", "Again");
    setup.server.deliver("INBOX", copy, 1);
    assert_eq!(counts(&setup.sync().await), (0, 1, 0));
    assert!(setup.documents().await.is_empty());
}

#[tokio::test]
async fn messages_can_be_marked_as_read() {
    let setup = Setup::new(json!({ "after_import": "mark_read", "from_contains": ["evn"] })).await;
    setup.server.deliver("INBOX", invoice("a"), 1);
    setup
        .server
        .deliver("INBOX", mail("b", "x@evn.example.com", "no files", &[]), 1);
    setup
        .server
        .deliver("INBOX", mail("c", "x@example.com", "other", &["c.pdf"]), 1);
    setup.sync().await;
    let read: Vec<bool> = setup.server.mail().folders[0]
        .messages
        .iter()
        .map(|m| m.is_read)
        .collect();
    assert_eq!(read, [true, false, false]);
}

#[tokio::test]
async fn messages_can_be_moved_and_are_not_taken_twice() {
    let target = "H&APM-a &AREBoQ-n";
    let setup = Setup::new(json!({
        "after_import": "move",
        "move_to_folder": "Hóa đơn",
    }))
    .await;
    setup.server.add_folder(target);
    setup.server.deliver("INBOX", invoice("a"), 1);
    setup.sync().await;
    {
        let mut mail = setup.server.mail();
        assert!(mail.folder("INBOX").messages.is_empty());
        assert_eq!(mail.folder(target).messages.len(), 1);
    }
    // The folder it is in now is read as well.
    setup
        .configure(json!({ "watch_folders": ["INBOX", "Hóa đơn"] }))
        .await;
    let downloads = setup.server.mail().count("BODY.PEEK[])");
    assert_eq!(counts(&setup.sync().await), (0, 0, 0));
    assert_eq!(setup.server.mail().count("BODY.PEEK[])"), downloads);
}

#[tokio::test]
async fn a_server_that_cannot_move_keeps_the_message() {
    let setup = Setup::new(json!({ "after_import": "move", "move_to_folder": "Done" })).await;
    setup.server.add_folder("Done");
    setup.server.mail().no_move = true;
    setup.server.deliver("INBOX", invoice("a"), 1);
    assert!(setup.sync().await.is_clean());
    setup.sync().await;
    let mut mail = setup.server.mail();
    assert!(mail.folder("INBOX").messages[0].is_read);
    assert_eq!(mail.folder("Done").messages.len(), 1);
}

#[tokio::test]
async fn a_move_that_failed_is_tried_again() {
    let setup = Setup::new(json!({ "after_import": "move", "move_to_folder": "Done" })).await;
    setup.server.deliver("INBOX", invoice("a"), 1);
    let outcome = setup.sync().await;
    assert_eq!((counts(&outcome), outcome.not_finished), ((1, 0, 0), 1));
    assert!(setup
        .stored()
        .await
        .last_error
        .unwrap()
        .contains("'Done' was not found"));

    setup.server.add_folder("Done");
    let downloads = setup.server.mail().count("BODY.PEEK[])");
    assert!(setup.sync().await.is_clean());
    let mut mail = setup.server.mail();
    assert_eq!(mail.count("BODY.PEEK[])"), downloads);
    assert_eq!(mail.folder("Done").messages.len(), 1);
}

#[tokio::test]
async fn renumbered_folders_are_read_again_without_harm() {
    let setup = Setup::new(json!({})).await;
    setup.server.deliver("INBOX", invoice("a"), 1);
    setup.server.deliver("INBOX", invoice("b"), 1);
    setup.sync().await;
    {
        let mut mail = setup.server.mail();
        let inbox = mail.folder("INBOX");
        inbox.validity = 2;
        // The number of "b" now belongs to another message.
        inbox.messages.remove(1);
        inbox.messages[0].uid = 5;
    }
    setup.server.mail().folder("INBOX").messages[0].uid = 1;
    let new = setup.server.deliver("INBOX", invoice("c"), 1);
    assert_eq!(new, 2);
    let downloads = setup.server.mail().count("BODY.PEEK[])");
    assert_eq!(counts(&setup.sync().await), (1, 0, 0));
    assert_eq!(setup.server.mail().count("BODY.PEEK[])"), downloads + 1);
}

#[tokio::test]
async fn a_broken_connection_is_made_again() {
    let setup = Setup::new(json!({})).await;
    for id in ["a", "b", "c"] {
        setup.server.deliver("INBOX", invoice(id), 1);
    }
    setup.server.mail().breaks = vec![(2, 1)];
    assert_eq!(counts(&setup.sync().await), (3, 0, 0));
    assert_eq!(setup.server.mail().connections, 2);
}

#[tokio::test]
async fn a_message_that_always_breaks_does_not_stop_the_others() {
    let setup = Setup::new(json!({})).await;
    for id in ["a", "b", "c"] {
        setup.server.deliver("INBOX", invoice(id), 1);
    }
    setup.server.mail().breaks = vec![(2, usize::MAX)];
    assert_eq!(counts(&setup.sync().await), (2, 0, 1));
    assert_eq!(setup.stored().await.status.to_string(), "error");
    let uri = format!("/api/source/errors?source_id={}", setup.source);
    let errors = setup.library.get(&uri).await;
    assert_eq!(errors[0]["resource_path"], "INBOX;UIDVALIDITY=1/;UID=2");

    // Not at once again, and not forever.
    assert_eq!(counts(&setup.sync().await), (0, 0, 0));
    for _ in 0..4 {
        setup.wait_out_the_pause().await;
        assert_eq!(counts(&setup.sync().await), (0, 0, 1));
    }
    setup.wait_out_the_pause().await;
    assert_eq!(counts(&setup.sync().await), (0, 0, 0));

    // Until somebody asks for it.
    setup.server.mail().breaks.clear();
    let retry = format!("/api/source/errors/{}/retry", text(&errors[0]["id"]));
    setup.library.ok("POST", &retry, json!({})).await;
    assert_eq!(counts(&setup.sync().await), (1, 0, 0));
    assert_eq!(setup.library.get(&uri).await[0]["resolved"], true);
}

#[tokio::test]
async fn a_server_that_goes_away_leaves_the_rest_for_later() {
    let setup = Setup::new(json!({})).await;
    for i in 0..10 {
        setup.server.deliver("INBOX", invoice(&format!("m{i}")), 1);
    }
    setup.server.mail().breaks = (1..=7).map(|uid| (uid, 2)).collect();
    // Newest first: 10, 9 and 8 arrive, 7 and 6 fail, 5 is the third in a row.
    let outcome = setup.sync().await;
    assert_eq!(counts(&outcome), (3, 0, 7), "{outcome:?}");
    assert!(outcome.failure_summary().unwrap().contains("broke off"));
    setup.server.mail().breaks.clear();
    setup.wait_out_the_pause().await;
    assert_eq!(counts(&setup.sync().await), (7, 0, 0));
}

#[tokio::test]
async fn an_unreadable_message_is_recorded_and_passed_over() {
    let setup = Setup::new(json!({})).await;
    setup.server.deliver("INBOX", invoice("a"), 1);
    let broken = invoice("b").replace("boundary=\"b1\"", "boundary=\"other\"");
    setup.server.deliver("INBOX", broken, 1);
    let garbled = setup.server.deliver("INBOX", invoice("c"), 1);
    setup.server.mail().garbled.insert(garbled);
    let outcome = setup.sync().await;
    assert_eq!(counts(&outcome), (1, 0, 2), "{outcome:?}");
}

#[tokio::test]
async fn one_missing_folder_does_not_stop_the_others() {
    let setup = Setup::new(json!({ "watch_folders": ["Gone", "INBOX"] })).await;
    setup.server.deliver("INBOX", invoice("a"), 1);
    let outcome = setup.sync().await;
    assert_eq!((outcome.processed, outcome.folders_failed), (1, 1));

    setup.configure(json!({ "watch_folders": ["Gone"] })).await;
    let error = setup.try_sync().await.unwrap_err().to_string();
    assert!(error.contains("'Gone' was not found"), "{error}");
}

#[tokio::test]
async fn a_stopped_sync_goes_on_where_it_was() {
    let setup = Setup::new(json!({})).await;
    for i in 0..20 {
        setup.server.deliver("INBOX", invoice(&format!("m{i}")), 1);
    }
    let service = SourceSyncService::new(setup.library.ctx.state().clone());
    let source = setup.stored().await;
    let db = &setup.library.ctx.state().db;
    assert!(db.start_sync_atomic(source.id).await.unwrap());
    let token = CancellationToken::new();
    let progress = Arc::new(SyncProgress::new());
    let stopper = {
        let (token, progress) = (token.clone(), progress.clone());
        tokio::spawn(async move {
            while progress.get_stats().unwrap().files_processed < 3 {
                tokio::time::sleep(std::time::Duration::from_millis(1)).await;
            }
            token.cancel();
        })
    };
    let first = service
        .sync_claimed_source(&source, false, token, &progress)
        .await
        .unwrap();
    stopper.await.unwrap();
    assert!(first.cancelled);
    assert!((3..20).contains(&first.processed), "{first:?}");
    let stats = progress.get_stats().unwrap();
    assert_eq!(stats.files_found, 20);

    let second = setup.sync().await;
    assert_eq!(first.processed + second.processed, 20);
}

/// The CA goes into the environment, so everything about certificates is in one test.
#[tokio::test]
async fn encrypted_connections_are_checked() {
    let tls = ImapServer::start(Security::Tls).await;
    let starttls = ImapServer::start(Security::StartTls).await;
    let plain = ImapServer::start(Security::None).await;
    let trusted = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(trusted.path(), format!("{}{}", tls.ca_pem, starttls.ca_pem)).unwrap();

    let library = Library::new().await;
    let test = async |server: &ImapServer, changes: Value| {
        let config = config_for(server, changes);
        let body = json!({ "source_type": "email", "config": config });
        library
            .ok("POST", "/api/sources/test/connection", body)
            .await
    };
    let untrusted = test(&tls, json!({ "encryption": "tls" })).await;
    assert_eq!(untrusted["code"], "certificate", "{untrusted}");

    std::env::set_var("SSL_CERT_FILE", trusted.path());
    let good = test(&tls, json!({ "encryption": "tls" })).await;
    let upgraded = test(&starttls, json!({ "encryption": "starttls" })).await;
    let wrong_name = test(&tls, json!({ "encryption": "tls", "host": "127.0.0.1" })).await;
    let not_offered = test(&plain, json!({ "encryption": "starttls" })).await;
    let not_encrypted = test(&plain, json!({ "encryption": "tls" })).await;
    std::env::remove_var("SSL_CERT_FILE");

    assert_eq!(good["success"], true, "{good}");
    assert_eq!(good["folders"], json!(["INBOX"]));
    assert_eq!(upgraded["success"], true, "{upgraded}");
    assert_eq!(starttls.mail().commands[0], "STARTTLS");
    assert_eq!(wrong_name["code"], "certificate");
    assert!(text(&wrong_name["message"]).contains("another address"));
    assert_eq!(not_offered["code"], "no_starttls");
    assert_eq!(plain.mail().count("LOGIN"), 0);
    assert_eq!(not_encrypted["code"], "tls");
}

#[tokio::test]
async fn a_connection_test_says_what_is_wrong() {
    let setup = Setup::new(json!({})).await;
    let test = async |changes: Value| {
        let body = json!({ "source_type": "email", "config": config_for(&setup.server, changes) });
        setup
            .library
            .ok("POST", "/api/sources/test/connection", body)
            .await
    };
    let wrong = test(json!({ "password": "guess" })).await;
    assert_eq!(
        (&wrong["success"], &wrong["code"]),
        (&json!(false), &json!("wrong_password"))
    );
    assert!(!wrong.to_string().contains("guess"));
    let missing = test(json!({ "watch_folders": ["Bills"] })).await;
    assert_eq!(missing["code"], "folder_missing");
    assert_eq!(missing["folders"], json!(["INBOX"]));
    assert_eq!(
        test(json!({ "watch_folders": ["inbox"] })).await["success"],
        true
    );
    assert_eq!(test(json!({ "port": 1 })).await["code"], "unreachable");
    assert_eq!(
        test(json!({ "host": "169.254.169.254" })).await["success"],
        false
    );

    // A saved source is tested with the password the server has.
    let uri = format!("/api/sources/{}/test", setup.source);
    assert_eq!(
        setup.library.ok("POST", &uri, Value::Null).await["success"],
        true
    );
    let mut config = config_for(&setup.server, json!({ "password": "" }));
    let saved = |config: &Value| json!({ "source_type": "email", "config": config, "source_id": setup.source });
    let uri = "/api/sources/test/connection";
    assert_eq!(
        setup.library.ok("POST", uri, saved(&config)).await["success"],
        true
    );
    // But not another server.
    config["host"] = json!("127.0.0.1");
    let (status, _) = setup.library.call("POST", uri, saved(&config)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn the_password_is_encrypted_and_never_shown() {
    let setup = Setup::new(json!({})).await;
    let secret = "correct";
    let stored = setup.stored().await.config;
    assert!(!stored.to_string().contains(secret));
    assert!(text(&stored["password"]).starts_with("v1:"));
    assert!(!format!("{:?}", setup.stored().await).contains("v1:"));

    let uri = format!("/api/sources/{}", setup.source);
    for shown in [
        setup.library.get("/api/sources").await[0].clone(),
        setup.library.get(&uri).await["source"].clone(),
        setup
            .library
            .ok("PUT", &uri, json!({ "name": "Post" }))
            .await,
    ] {
        assert_eq!(shown["config"]["has_password"], true);
        assert!(shown["config"].get("password").is_none(), "{shown}");
    }

    // Changing something else keeps it.
    setup.configure(json!({ "from_contains": ["evn"] })).await;
    setup.server.deliver("INBOX", invoice("a"), 1);
    assert_eq!(counts(&setup.sync().await), (1, 0, 0));

    // With another key it has to be entered again.
    sqlx::query("UPDATE server_secrets SET value = 'another' WHERE name = 'source_secrets_key'")
        .execute(&setup.library.ctx.state().db.pool)
        .await
        .unwrap();
    let error = setup.try_sync().await.unwrap_err().to_string();
    assert!(error.contains("Enter the password again"), "{error}");
    setup
        .library
        .ok(
            "PUT",
            &uri,
            json!({ "config": config_for(&setup.server, json!({})) }),
        )
        .await;
    setup.sync().await;
}

#[tokio::test]
async fn a_mailbox_belongs_to_its_owner() {
    let mut setup = Setup::new(json!({})).await;
    setup.server.deliver("INBOX", invoice("a"), 1);
    let broken = invoice("b").replace("boundary=\"b1\"", "boundary=\"other\"");
    setup.server.deliver("INBOX", broken, 1);
    setup.sync().await;

    let auth = setup.library.ctx.auth_helper();
    let other = auth.create_test_user().await;
    setup.library.token = auth.login_user(&other.username, &other.password).await;
    let library = &setup.library;
    assert_eq!(library.get("/api/sources").await, json!([]));
    assert_eq!(library.get("/api/source/errors").await, json!([]));
    let uri = format!("/api/sources/{}", setup.source);
    let config = json!({ "source_type": "email", "source_id": setup.source,
        "config": config_for(&setup.server, json!({ "password": "" })) });
    for (method, uri, body) in [
        ("GET", uri.clone(), Value::Null),
        ("PUT", uri.clone(), json!({ "name": "Mine" })),
        ("POST", format!("{uri}/test"), Value::Null),
        ("POST", "/api/sources/test/connection".to_string(), config),
        ("DELETE", uri.clone(), Value::Null),
    ] {
        let status = library.status_of(method, &uri, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}");
    }
}

#[tokio::test]
async fn a_configuration_is_checked_before_it_is_saved() {
    let library = Library::new().await;
    let server = ImapServer::start(Security::None).await;
    for wrong in [
        json!({ "host": "" }),
        json!({ "host": "https://mail.example.com" }),
        json!({ "username": " " }),
        json!({ "password": "" }),
        json!({ "port": 0 }),
        json!({ "encryption": "ssl" }),
        json!({ "watch_folders": [] }),
        json!({ "watch_folders": ["x".repeat(256)] }),
        json!({ "max_age_days": -1 }),
        json!({ "min_image_kb": -1 }),
        json!({ "after_import": "delete" }),
        json!({ "after_import": "move" }),
        json!({ "after_import": "move", "move_to_folder": "INBOX" }),
        json!({ "auto_sync": true, "sync_interval_minutes": 1 }),
    ] {
        let body = json!({ "name": "Mail", "source_type": "email", "config": config_for(&server, wrong.clone()) });
        let status = library.status_of("POST", "/api/sources", body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{wrong}");
    }
}
