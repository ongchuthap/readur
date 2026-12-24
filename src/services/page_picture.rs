//! The first page of a document, large enough to read its heading on a card.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use tokio::{fs, process::Command, sync::Semaphore, time::timeout};
use uuid::Uuid;

use super::file_service::FileService;
use crate::photos::{decode, render};

/// Longest side in pixels.
const SIDE: u32 = 720;
const QUALITY: u8 = 82;
/// A page that takes longer to draw is not worth waiting for on a card.
const DRAWING_LIMIT: Duration = Duration::from_secs(30);

/// A library page asks for dozens at once; each one drawn takes a processor.
static BUSY: Semaphore = Semaphore::const_new(2);

/// Name of the file kept for a document, for deleting it with the document.
pub fn file_name(document_id: Uuid) -> String {
    format!("{document_id}_page.jpg")
}

/// Whether documents of this type have a page to show at all.
pub fn exists_for(mime_type: &str) -> bool {
    mime_type == "application/pdf" || mime_type.starts_with("image/")
}

/// The page as JPEG, drawn once and kept next to the thumbnails.
pub async fn load(files: &FileService, document_id: Uuid, file_path: &str) -> Result<Vec<u8>> {
    let kept = files.get_thumbnails_path().join(file_name(document_id));
    if let Ok(page) = fs::read(&kept).await {
        return Ok(page);
    }
    let _turn = BUSY.acquire().await?;
    // Whoever had the turn before may have drawn it.
    if let Ok(page) = fs::read(&kept).await {
        return Ok(page);
    }
    let data = files.read_file(file_path).await?;
    let page = if data.starts_with(b"%PDF") {
        first_pdf_page(data).await?
    } else {
        data
    };
    let page = tokio::task::spawn_blocking(move || {
        let picture = decode::upright(&page)?;
        let small = picture.width().max(picture.height()) <= SIDE;
        let shown = if small {
            picture
        } else {
            picture.thumbnail(SIDE, SIDE)
        };
        render::jpeg(&shown, QUALITY)
    })
    .await??;
    fs::create_dir_all(files.get_thumbnails_path()).await?;
    crate::storage::local::write_durably(&kept, &page).await?;
    Ok(page)
}

async fn first_pdf_page(data: Vec<u8>) -> Result<Vec<u8>> {
    let folder = crate::config::temp_dir().join(format!("page_{}", Uuid::new_v4()));
    fs::create_dir_all(&folder).await?;
    let drawn = draw(&folder, data).await;
    let _ = fs::remove_dir_all(&folder).await;
    drawn
}

async fn draw(folder: &Path, data: Vec<u8>) -> Result<Vec<u8>> {
    let pdf: PathBuf = folder.join("in.pdf");
    fs::write(&pdf, data).await?;
    let command = Command::new("pdftoppm")
        .args(["-f", "1", "-l", "1", "-singlefile", "-png", "-scale-to"])
        .arg(SIDE.to_string())
        .arg(&pdf)
        .arg(folder.join("out"))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .status();
    let status = timeout(DRAWING_LIMIT, command)
        .await
        .context("drawing the page took too long")??;
    if !status.success() {
        bail!("the first page cannot be drawn");
    }
    Ok(fs::read(folder.join("out.png")).await?)
}
