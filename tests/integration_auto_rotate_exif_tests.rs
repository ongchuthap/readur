//! Pictures are stored as they were received, and turned upright only where they are looked at:
//! turning the file itself would lose quality and what the camera wrote.

use anyhow::{Context, Result};
use uuid::Uuid;

use readur::{
    ingestion::document_ingestion::{
        DeduplicationPolicy, DocumentIngestionRequest, DocumentIngestionService, IngestionResult,
    },
    models::{CreateUser, Document, UpdateSettings, UserRole},
    test_utils::{TestConfigBuilder, TestContext},
};

/// The test pictures as (name, size a person sees). The sensor saw all of them as 40 by 20.
const PICTURES: [(&str, (u32, u32)); 9] = [
    ("exif_orientation_1_normal.jpg", (40, 20)),
    ("exif_orientation_2_flip_horizontal.jpg", (40, 20)),
    ("exif_orientation_3_rotate_180.jpg", (40, 20)),
    ("exif_orientation_4_flip_vertical.jpg", (40, 20)),
    ("exif_orientation_5_transpose.jpg", (20, 40)),
    ("exif_orientation_6_rotate_90_cw.jpg", (20, 40)),
    ("exif_orientation_7_transverse.jpg", (20, 40)),
    ("exif_orientation_8_rotate_270_cw.jpg", (20, 40)),
    ("exif_orientation_none.jpg", (40, 20)),
];

struct Library {
    ctx: TestContext,
    user_id: Uuid,
    // Stored files go here (not ./test-uploads) and are removed with the context.
    _files: tempfile::TempDir,
}

impl Library {
    async fn new() -> Result<Self> {
        let files = tempfile::tempdir()?;
        let path = files.path().to_str().context("a path in UTF-8")?;
        let config = TestConfigBuilder::default().with_upload_path(path);
        let ctx = TestContext::with_config(config).await;
        let suffix = Uuid::new_v4().simple();
        let user = ctx.state().db.create_user(CreateUser {
            username: format!("upright_{suffix}"),
            email: format!("upright_{suffix}@example.com"),
            password: "test_password".to_string(),
            role: Some(UserRole::User),
        });
        let user_id = user.await?.id;
        let settings: UpdateSettings =
            serde_json::from_value(serde_json::json!({ "auto_rotate_images": true }))?;
        let db = &ctx.state().db;
        db.create_or_update_settings(user_id, &settings).await?;
        Ok(Self {
            ctx,
            user_id,
            _files: files,
        })
    }

    async fn add(&self, name: &str, mime_type: &str, data: &[u8]) -> Result<Document> {
        let state = self.ctx.state();
        let service =
            DocumentIngestionService::new(state.db.clone(), (*state.file_service).clone());
        let request = DocumentIngestionRequest {
            filename: name.to_string(),
            original_filename: name.to_string(),
            file_data: data.to_vec(),
            mime_type: mime_type.to_string(),
            user_id: self.user_id,
            deduplication_policy: DeduplicationPolicy::ReturnExisting,
            source_type: Some("test".to_string()),
            source_id: None,
            original_created_at: None,
            original_modified_at: None,
            source_path: None,
            file_permissions: None,
            file_owner: None,
            file_group: None,
            source_metadata: None,
        };
        match service.ingest_document(request).await? {
            IngestionResult::Created(document) => Ok(document),
            other => anyhow::bail!("expected a new document, got {other:?}"),
        }
    }
}

#[tokio::test]
async fn every_file_is_stored_as_it_was_received() -> Result<()> {
    let library = Library::new().await?;
    for (name, _) in PICTURES {
        let data = std::fs::read(format!("test_files/{name}"))?;
        let document = library.add(name, "image/jpeg", &data).await?;
        assert!(std::fs::read(&document.file_path)? == data, "{name}");
    }
    let half_a_picture = [0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0x4A, 0x46, 0x49, 0x46];
    let document = library
        .add("cut.jpg", "image/jpeg", &half_a_picture)
        .await?;
    assert_eq!(std::fs::read(&document.file_path)?, half_a_picture);
    let document = library.add("note.txt", "text/plain", b"a note").await?;
    assert_eq!(std::fs::read(&document.file_path)?, b"a note");
    Ok(())
}

#[tokio::test]
async fn thumbnails_are_upright() -> Result<()> {
    let library = Library::new().await?;
    let files = &library.ctx.state().file_service;
    for (name, (width, height)) in PICTURES {
        let data = std::fs::read(format!("test_files/{name}"))?;
        let document = library.add(name, "image/jpeg", &data).await?;
        let thumbnail = files
            .get_or_generate_thumbnail(&document.file_path, &document.filename)
            .await?;
        let thumbnail = image::load_from_memory(&thumbnail)?;
        let wide = thumbnail.width() > thumbnail.height();
        assert_eq!(wide, width > height, "{name}");
    }
    Ok(())
}
