//! What repeated scans of a watch folder do: a file that could not be imported
//! is tried again, and a deleted document stays deleted, also after a restart,
//! until its file is taken off the ignored-files list.

use std::collections::HashMap;
use std::path::Path;

use readur::{
    models::{CreateUser, UserRole},
    scheduling::{
        watch_owner::WatchFolderOwner,
        watcher::{scan_directory, FileOutcome, WatchContext},
    },
    test_utils::{TestConfigBuilder, TestContext},
};
use uuid::Uuid;

struct Fixture {
    ctx: TestContext,
    watcher: WatchContext,
    admin: Uuid,
    watched: tempfile::TempDir,
    uploads: tempfile::TempDir,
}

impl Fixture {
    async fn new() -> Self {
        let uploads = tempfile::tempdir().unwrap();
        let ctx = TestContext::with_config(
            TestConfigBuilder::default().with_upload_path(uploads.path().to_str().unwrap()),
        )
        .await;
        let admin = CreateUser {
            username: "watch-admin".into(),
            email: "watch-admin@example.com".into(),
            password: "password123".into(),
            role: Some(UserRole::Admin),
        };
        let admin = ctx.state.db.create_user(admin).await.unwrap().id;
        let watched = tempfile::tempdir().unwrap();
        let mut config = ctx.state.config.clone();
        config.watch_folder = watched.path().to_string_lossy().into_owned();
        config.file_stability_check_ms = Some(20);
        config.allowed_file_types = ["txt", "webp", "heic", "heif"].map(String::from).to_vec();
        let watcher = WatchContext {
            config,
            db: ctx.state.db.clone(),
            file_service: ctx.state.file_service.clone(),
            queue_service: (*ctx.state.queue_service).clone(),
            user_watch_manager: None,
            owner: WatchFolderOwner::named("watch-admin"),
            refusals: Default::default(),
        };
        Self {
            ctx,
            watcher,
            admin,
            watched,
            uploads,
        }
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.watched.path().join(name), text).unwrap();
    }

    async fn scan(
        &self,
        known: &mut HashMap<(std::path::PathBuf, std::time::SystemTime), FileOutcome>,
    ) {
        scan_directory(&self.watcher.config.watch_folder, known, &self.watcher)
            .await
            .unwrap();
    }

    async fn documents(&self) -> Vec<(Uuid, String)> {
        let db = &self.ctx.state.db;
        let found = db.get_documents_by_user(self.admin, 100, 0).await.unwrap();
        let mut names: Vec<_> = found
            .into_iter()
            .map(|doc| (doc.id, doc.original_filename))
            .collect();
        names.sort_by(|a, b| a.1.cmp(&b.1));
        names
    }

    async fn names(&self) -> Vec<String> {
        let documents = self.documents().await;
        documents.into_iter().map(|(_, name)| name).collect()
    }
}

/// Storing fails while something else has the folder's name.
fn block_storage(uploads: &Path) {
    let _ = std::fs::remove_dir_all(uploads.join("documents"));
    std::fs::write(uploads.join("documents"), "in the way").unwrap();
}

#[tokio::test]
async fn a_failed_import_is_tried_again_at_the_next_scan() {
    let fixture = Fixture::new().await;
    fixture.write("a.txt", "the first file");
    let mut known = HashMap::new();
    block_storage(fixture.uploads.path());
    fixture.scan(&mut known).await;
    assert!(fixture.documents().await.is_empty());
    assert!(known.is_empty());

    std::fs::remove_file(fixture.uploads.path().join("documents")).unwrap();
    fixture.scan(&mut known).await;
    assert_eq!(fixture.names().await, ["a.txt"]);
    assert_eq!(known.len(), 1);
}

#[tokio::test]
async fn photos_of_phones_and_the_web_are_imported() {
    let fixture = Fixture::new().await;
    for name in ["a.webp", "b.heic", "c.HEIF", "d.exe"] {
        fixture.write(name, name);
    }
    fixture.scan(&mut HashMap::new()).await;
    assert_eq!(fixture.names().await, ["a.webp", "b.heic", "c.HEIF"]);
}

/// Each folder's scan used to forget the files of the other.
#[tokio::test]
async fn two_watched_folders_share_what_is_known() {
    let fixture = Fixture::new().await;
    fixture.write("a.txt", "in the first folder");
    let other = tempfile::tempdir().unwrap();
    std::fs::write(other.path().join("b.txt"), "in the second folder").unwrap();
    let mut known = HashMap::new();
    fixture.scan(&mut known).await;
    let second = other.path().to_str().unwrap();
    scan_directory(second, &mut known, &fixture.watcher)
        .await
        .unwrap();
    assert_eq!(known.len(), 2);
    std::fs::remove_file(other.path().join("b.txt")).unwrap();
    scan_directory(second, &mut known, &fixture.watcher)
        .await
        .unwrap();
    assert_eq!(known.len(), 1);
}

#[tokio::test]
async fn a_deleted_document_stays_deleted_until_it_is_allowed_again() {
    let fixture = Fixture::new().await;
    fixture.write("keep.txt", "a file to keep");
    fixture.write("drop.txt", "a file to delete");
    fixture.scan(&mut HashMap::new()).await;
    let documents = fixture.documents().await;
    let (dropped, name) = &documents[0];
    assert_eq!(name, "drop.txt");
    let db = &fixture.ctx.state.db;
    let deleted = db
        .delete_document_by_user(*dropped, fixture.admin, UserRole::Admin, "deleted by user")
        .await
        .unwrap();
    assert!(deleted);

    // A restarted server knows nothing of earlier scans
    let mut known = HashMap::new();
    fixture.scan(&mut known).await;
    assert_eq!(fixture.names().await, ["keep.txt"]);

    let (entry, source_type): (Uuid, String) =
        sqlx::query_as("SELECT id, source_type FROM ignored_files WHERE ignored_by = $1")
            .bind(fixture.admin)
            .fetch_one(db.get_pool())
            .await
            .unwrap();
    assert_eq!(source_type, "watch_folder");
    readur::db::ignored_files::delete_ignored_file(db.get_pool(), entry, fixture.admin)
        .await
        .unwrap();
    fixture.scan(&mut known).await;
    assert_eq!(fixture.names().await, ["drop.txt", "keep.txt"]);
}
