//! Reads pictures as they arrive: what the camera wrote, the sizes they are shown in, and the
//! faces in them.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use chrono::Local;
use tokio::sync::OnceCell;
use tracing::{error, info, warn};

use super::faces::{self, models, Models};
use super::{decode, exif, look, render};
use crate::db::photos::{PhotoJob, PhotoRead};
use crate::db::Database;
use crate::places;
use crate::services::file_service::FileService;

const IDLE: Duration = Duration::from_secs(2);
const TROUBLE: Duration = Duration::from_secs(30);
/// How often pictures that could not be read are tried again: a missing program or an unreachable
/// disk may be back.
const RETRY: Duration = Duration::from_secs(24 * 3600);
/// Pictures read at once. Each holds its pixels in memory: 150 MB for 50 megapixels.
const AT_ONCE: i64 = 2;

pub struct Worker {
    db: Database,
    files: FileService,
    models_dir: PathBuf,
    /// `None` inside when the files cannot be used.
    models: OnceCell<Option<Arc<Models>>>,
}

impl Worker {
    pub fn new(db: Database, files: FileService, models_dir: PathBuf) -> Self {
        Self {
            db,
            files,
            models_dir,
            models: OnceCell::new(),
        }
    }

    /// Runs forever.
    pub async fn run(self) {
        if !models::installed(&self.models_dir) {
            info!(
                "Face models not found in {}: photos are shown without people",
                self.models_dir.display()
            );
        }
        let mut retried: Option<Instant> = None;
        loop {
            if retried.is_none_or(|at| at.elapsed() > RETRY) {
                retried = Some(Instant::now());
                self.retry_failed().await;
            }
            let pause = match self.drain_once().await {
                Ok(0) => IDLE,
                Ok(_) => continue,
                Err(e) => {
                    error!("Photo queue: {e:#}");
                    TROUBLE
                }
            };
            tokio::time::sleep(pause).await;
        }
    }

    async fn retry_failed(&self) {
        if let Err(e) = self.db.retry_failed_photos().await {
            error!("Unreadable photos not tried again: {e:#}");
        }
    }

    /// Reads a few pictures; returns how many.
    pub async fn drain_once(&self) -> Result<usize> {
        let unusable = matches!(self.models.get(), Some(None));
        let faces = !unusable && models::installed(&self.models_dir);
        let jobs = self.db.claim_photos(AT_ONCE, faces).await?;
        let read = futures::future::join_all(jobs.iter().map(|job| self.process(job))).await;
        read.into_iter().collect::<Result<Vec<()>>>()?;
        Ok(jobs.len())
    }

    async fn process(&self, job: &PhotoJob) -> Result<()> {
        match self.read(job).await {
            Ok(read) => {
                if !self.db.store_photo(job, &read).await? {
                    render::discard(&self.files, job.document_id).await;
                }
                Ok(())
            }
            Err(e) => {
                warn!("Picture {} not read: {e:#}", job.document_id);
                self.db.fail_photo(job, &format!("{e:#}")).await
            }
        }
    }

    async fn read(&self, job: &PhotoJob) -> Result<PhotoRead> {
        let models = if job.wants_faces {
            self.models().await
        } else {
            None
        };
        let data = self.files.read_file(&job.file_path).await?;
        let owned = job.clone();
        let (read, sizes) =
            tokio::task::spawn_blocking(move || look_at(&owned, &data, models.as_deref()))
                .await??;
        render::keep(&self.files, job.document_id, sizes).await?;
        Ok(read)
    }

    /// Loaded once. A damaged file costs the people in the photos, not the photos.
    async fn models(&self) -> Option<Arc<Models>> {
        let load = || async {
            let dir = self.models_dir.clone();
            match tokio::task::spawn_blocking(move || Models::load(&dir)).await {
                Ok(Ok(models)) => Some(Arc::new(models)),
                Ok(Err(e)) => {
                    error!("Face models not usable, download them again: {e:#}");
                    None
                }
                Err(e) => {
                    error!("Face models not loaded: {e}");
                    None
                }
            }
        };
        self.models.get_or_init(load).await.clone()
    }
}

/// Everything that takes time or memory, off the async threads.
fn look_at(
    job: &PhotoJob,
    data: &[u8],
    models: Option<&Models>,
) -> Result<(PhotoRead, Result<[Vec<u8>; 2]>)> {
    let taken = exif::read(data);
    let picture = decode::upright(data)?;
    let looks_like_paper = look::is_paper(&picture);
    let faces = match models {
        Some(models) if !looks_like_paper || job.said_photo => {
            // Trying again would end the same way.
            Some(faces::read(models, &picture).unwrap_or_else(|e| {
                warn!("Faces of {} not read: {e:#}", job.document_id);
                Vec::new()
            }))
        }
        _ => None,
    };
    let (taken_at, taken_from) = match (taken.at, look::time_in_name(&job.name)) {
        (Some(at), _) => (at, "exif"),
        (None, Some(at)) => (at, "name"),
        (None, None) => (job.file_time.with_timezone(&Local).naive_local(), "file"),
    };
    let read = PhotoRead {
        taken_at,
        taken_from,
        width: i32::try_from(picture.width())?,
        height: i32::try_from(picture.height())?,
        position: taken.position,
        place: taken.position.and_then(|(lat, lon)| places::near(lat, lon)),
        camera: taken.camera,
        details: taken.details.into(),
        looks_like_paper,
        faces,
    };
    Ok((read, render::make_all(&picture)))
}
