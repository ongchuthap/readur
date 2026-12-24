//! Checks whether every stored file is there and as it was received, and finds files that belong
//! to no document. One check at a time, slowly enough that nobody waits for a page because of it.

pub mod files;
pub mod left_over;

use std::sync::atomic::{AtomicBool, AtomicI64, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use sha2::{Digest, Sha256};
use tracing::{error, info, warn};
use uuid::Uuid;

use crate::{
    db::library_checks::{NewFindings, Progress, StoredFile},
    errors::ApiError,
    models::{
        library_check::{
            CheckRun, FindingKind, LibraryCheck, LibraryFinding, LibraryFindings, RemovedLeftOver,
        },
        CreateNotification, User,
    },
    photos::render,
    services::{
        knowledge::{bad_request, internal},
        page_picture,
    },
    utils::hash::to_hex,
    AppState,
};
use files::{Expected, FileState};
use left_over::Owned;

/// How often the check says how far it is, and hears that it should stop.
const REPORT_EVERY: Duration = Duration::from_secs(1);
const LOOK_EVERY: Duration = Duration::from_secs(60 * 60);
/// A server that starts has more urgent things to do.
const FIRST_LOOK: Duration = Duration::from_secs(10 * 60);
const FILES_AT_A_TIME: i64 = 200;
/// Storage that gives no answer this often in a row is away, not damaged.
const SILENT_STORAGE: u32 = 5;
/// Making a thumbnail takes the whole file into memory; one of a larger file is left to the
/// moment somebody looks at it.
const LARGEST_FOR_PICTURE: i64 = 64 * 1024 * 1024;

/// The check was asked to stop.
#[derive(Debug, thiserror::Error)]
#[error("the check was stopped")]
pub struct Stopped;

#[derive(Debug, Default)]
struct Counters {
    stop: AtomicBool,
    checked: AtomicI64,
    skipped: AtomicI64,
    bytes: AtomicI64,
    pictures: AtomicI64,
}

/// How far a check is, and whether it should go on.
#[derive(Debug, Clone, Default)]
pub struct Watch(Arc<Counters>);

impl Watch {
    pub fn read(&self, bytes: u64) {
        self.0.bytes.fetch_add(bytes as i64, Relaxed);
    }

    pub fn go_on(&self) -> Result<()> {
        if self.0.stop.load(Relaxed) {
            return Err(Stopped.into());
        }
        Ok(())
    }

    fn progress(&self) -> Progress {
        Progress {
            checked: self.0.checked.load(Relaxed),
            skipped: self.0.skipped.load(Relaxed),
            bytes: self.0.bytes.load(Relaxed),
            pictures: self.0.pictures.load(Relaxed),
        }
    }
}

/// Starts a check in the background; 409 when one is running.
pub async fn start(state: &Arc<AppState>, read_everything: bool) -> Result<CheckRun, ApiError> {
    let run = state.db.begin_library_check(read_everything).await;
    let run = run
        .map_err(|e| internal("start the check", e))?
        .ok_or_else(|| ApiError::Conflict {
            message: "The library is being checked already".into(),
        })?;
    let (state, started) = (state.clone(), run.clone());
    tokio::spawn(async move { perform(&state, &started).await });
    Ok(run)
}

/// Does a check that was begun, to its end.
pub async fn perform(state: &AppState, run: &CheckRun) {
    let watch = Watch::default();
    let outcome = tokio::select! {
        outcome = check_everything(state, run, &watch) => outcome,
        never = report(state, run.id, &watch) => match never {},
    };
    note_progress(state, run.id, &watch).await;
    let end = end_of(outcome);
    info!("Library check {end}: {:?}", watch.progress());
    tell_new_findings(state).await;
    if let Err(e) = state.db.end_library_check(run.id, end).await {
        error!("Could not record the end of the library check: {e:#}");
    }
}

fn end_of(outcome: Result<()>) -> &'static str {
    match outcome {
        Ok(()) => "finished",
        Err(e) if e.is::<Stopped>() => "stopped",
        Err(e) => {
            error!("The library check failed: {e:#}");
            "failed"
        }
    }
}

/// Says how far the check is for as long as it runs; never ends by itself.
async fn report(state: &AppState, run: Uuid, watch: &Watch) -> std::convert::Infallible {
    loop {
        note_progress(state, run, watch).await;
        tokio::time::sleep(REPORT_EVERY).await;
    }
}

async fn note_progress(state: &AppState, run: Uuid, watch: &Watch) {
    match state.db.note_library_check(run, watch.progress()).await {
        Ok(true) => {}
        Ok(false) => watch.0.stop.store(true, Relaxed),
        Err(e) => warn!("Could not record how far the library check is: {e:#}"),
    }
}

async fn check_everything(state: &AppState, run: &CheckRun, watch: &Watch) -> Result<()> {
    let mut last = None;
    let mut silent = 0;
    loop {
        let files = state.db.stored_files_after(last, FILES_AT_A_TIME).await?;
        let Some(end) = files.last().map(|file| file.id) else {
            break;
        };
        last = Some(end);
        for file in &files {
            watch.go_on()?;
            let begun = Instant::now();
            match check_file(state, run, file, watch).await {
                Ok(()) => silent = 0,
                Err(e) if e.is::<Stopped>() => return Err(e),
                Err(e) => {
                    silent += 1;
                    if silent >= SILENT_STORAGE {
                        return Err(e.context("the storage does not answer"));
                    }
                    warn!("Could not check document {}: {e:#}", file.id);
                    watch.0.skipped.fetch_add(1, Relaxed);
                }
            }
            watch.0.checked.fetch_add(1, Relaxed);
            tokio::time::sleep(rest(begun.elapsed())).await;
        }
    }
    find_left_over(state, run.id, watch).await
}

/// The pause after a file: half as long as it took, so that others get their turn at the disk.
fn rest(took: Duration) -> Duration {
    (took / 2).clamp(Duration::from_millis(2), Duration::from_secs(1))
}

async fn check_file(
    state: &AppState,
    run: &CheckRun,
    file: &StoredFile,
    watch: &Watch,
) -> Result<()> {
    let db = &state.db;
    let mut found = look_at(state, run, file, watch).await?;
    if found != FileState::Good {
        // The document may have been deleted, or its file moved to a bucket, since it was listed.
        let Some(now) = db.stored_file(file.id).await? else {
            return Ok(());
        };
        if now.file_path != file.file_path {
            found = look_at(state, run, &now, watch).await?;
        }
    }
    match found {
        FileState::Good => {
            db.forget_bad_file(file.id).await?;
            if reads(state, run, file) {
                make_pictures(state, file, watch).await;
            }
            Ok(())
        }
        FileState::Missing => {
            db.note_bad_file(run.id, file.id, FindingKind::Missing, None)
                .await
        }
        FileState::Damaged { size } => {
            let size = size.map(|size| size as i64);
            db.note_bad_file(run.id, file.id, FindingKind::Damaged, size)
                .await
        }
    }
}

/// Whether the check may fetch this file. From a bucket that costs time and money.
fn reads(state: &AppState, run: &CheckRun, file: &StoredFile) -> bool {
    run.read_everything || !state.file_service.is_remote(&file.file_path)
}

async fn look_at(
    state: &AppState,
    run: &CheckRun,
    file: &StoredFile,
    watch: &Watch,
) -> Result<FileState> {
    let read = reads(state, run, file);
    let expected = expected(file);
    files::inspect(&state.file_service, &file.file_path, &expected, read, watch).await
}

pub fn expected(file: &StoredFile) -> Expected {
    Expected {
        size: file.file_size,
        sha256: file.file_hash.clone(),
        accepted: file.accepted.clone(),
    }
}

/// Makes the pictures of a document again that are shown in lists and are not there. One that
/// cannot be drawn is no worse than before.
async fn make_pictures(state: &AppState, file: &StoredFile, watch: &Watch) {
    if file.file_size > LARGEST_FOR_PICTURE {
        return;
    }
    let folder = state.file_service.get_thumbnails_path();
    let lacks = |name: String| !folder.join(name).exists();
    let made = if file.is_photo {
        if !render::file_names(file.id).into_iter().any(lacks) {
            return;
        }
        let size = render::Size::Thumb;
        let _ = tokio::fs::remove_file(folder.join(&render::file_names(file.id)[0])).await;
        render::rendition(&state.file_service, file.id, &file.file_path, size).await
    } else if page_picture::exists_for(&file.mime_type) && lacks(page_picture::file_name(file.id)) {
        page_picture::load(&state.file_service, file.id, &file.file_path).await
    } else {
        return;
    };
    match made {
        Ok(_) => {
            watch.0.pictures.fetch_add(1, Relaxed);
        }
        Err(e) => info!("No thumbnail of document {}: {e:#}", file.id),
    }
}

async fn owned(state: &AppState) -> Result<Owned> {
    let (ids, paths) = state.db.owners_of_files().await?;
    Ok(Owned::new(ids, paths))
}

fn upload_directory(state: &AppState) -> std::path::PathBuf {
    state.file_service.get_subdirectory_path("")
}

async fn find_left_over(state: &AppState, run: Uuid, watch: &Watch) -> Result<()> {
    let known = owned(state).await?;
    let (root, looking) = (upload_directory(state), watch.clone());
    let found =
        tokio::task::spawn_blocking(move || left_over::find(&root, &known, &looking)).await??;
    let files: Vec<(String, i64)> = found
        .into_iter()
        .map(|file| (file.path, file.size as i64))
        .collect();
    state.db.note_left_over(run, &files).await
}

async fn tell_new_findings(state: &AppState) {
    let new = state.db.take_new_findings().await.unwrap_or_else(|e| {
        warn!("Could not tell what the library check found: {e:#}");
        Vec::new()
    });
    for found in new {
        let user_id = found.0;
        let told = state
            .db
            .create_notification(user_id, &notification(found))
            .await;
        if let Err(e) = told {
            warn!("Could not tell user {user_id} what the library check found: {e:#}");
        }
    }
}

/// In Vietnamese, as every notification that is not about a source.
fn notification((_, missing, damaged, left_over): NewFindings) -> CreateNotification {
    let parts = [
        (missing, "tệp bị mất"),
        (damaged, "tệp bị hỏng"),
        (left_over, "tệp thừa"),
    ];
    let parts: Vec<String> = parts
        .iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, what)| format!("{count} {what}"))
        .collect();
    let lost = missing + damaged > 0;
    CreateNotification {
        notification_type: if lost { "warning" } else { "info" }.into(),
        title: if lost {
            "Có tệp gốc cần xem lại"
        } else {
            "Có tệp thừa trong kho"
        }
        .into(),
        message: format!("Lần kiểm tra vừa rồi thấy {}.", parts.join(", ")),
        action_url: Some("/settings/library".into()),
        metadata: Some(
            serde_json::json!({ "missing": missing, "damaged": damaged, "left_over": left_over }),
        ),
    }
}

/// The last check, and how much is wrong now of what the user may see.
pub async fn status(state: &AppState, user: &User) -> Result<LibraryCheck, ApiError> {
    let failed = |e| internal("read the library check", e);
    state.db.close_lost_library_checks().await.map_err(failed)?;
    let run = state.db.last_library_check().await.map_err(failed)?;
    let counts = state.db.count_findings(user.id, user.role).await;
    let (missing, damaged, left_over, left_over_size) = counts.map_err(failed)?;
    Ok(LibraryCheck {
        run,
        missing,
        damaged,
        left_over,
        left_over_size,
        every_days: state.config.library.check_days,
        remote_storage: state.file_service.storage_type() != "local",
    })
}

/// Asks the running check to stop; 404 when none is running.
pub async fn stop(state: &AppState) -> Result<(), ApiError> {
    let stopped = state.db.stop_library_check().await;
    match stopped.map_err(|e| internal("stop the check", e))? {
        true => Ok(()),
        false => Err(ApiError::NotFound),
    }
}

pub async fn findings(
    state: &AppState,
    user: &User,
    kind: Option<FindingKind>,
    limit: i64,
    offset: i64,
) -> Result<LibraryFindings, ApiError> {
    let (limit, offset) = (limit.clamp(1, 1000), offset.max(0));
    let found = state
        .db
        .list_findings(user.id, user.role, kind, limit, offset)
        .await;
    let (findings, total) = found.map_err(|e| internal("list what is wrong", e))?;
    Ok(LibraryFindings { findings, total })
}

/// The document a finding is about, for its owner or an admin.
async fn document_of(
    state: &AppState,
    user: &User,
    finding: Uuid,
) -> Result<(LibraryFinding, crate::models::Document), ApiError> {
    let failed = |e| internal("load the finding", e);
    let found = state.db.finding(finding, user.id, user.role).await;
    let finding = found.map_err(failed)?.ok_or(ApiError::NotFound)?;
    let id = finding.document_id.ok_or(ApiError::NotFound)?;
    let document = state.db.get_document_by_id(id, user.id, user.role).await;
    let document = document.map_err(failed)?.ok_or(ApiError::NotFound)?;
    Ok((finding, document))
}

/// Puts a missing or damaged file back in place. Only the same file will do: the text, the
/// metadata and everything filed with the document are about that one.
pub async fn replace(
    state: &AppState,
    user: &User,
    finding: Uuid,
    data: Vec<u8>,
) -> Result<(), ApiError> {
    let (_, document) = document_of(state, user, finding).await?;
    let (data, hash) = tokio::task::spawn_blocking(move || {
        let hash = to_hex(&Sha256::digest(&data));
        (data, hash)
    })
    .await
    .map_err(|e| internal("read the file", e))?;
    let same = match &document.file_hash {
        Some(received) => *received == hash,
        None => document.file_size == data.len() as i64,
    };
    if !same {
        return Err(bad_request(
            "This is another file. Choose the one that was added at first; its content must be the same.",
        ));
    }
    let failed = |e| internal("put the file back", e);
    let path = state.file_service.put_back(&document, &data).await;
    let path = path.map_err(failed)?;
    state
        .db
        .file_put_back(document.id, &path)
        .await
        .map_err(failed)?;
    info!("The file of document {} was put back", document.id);
    Ok(())
}

/// Takes a file that differs from what was received as it is from now on.
pub async fn accept(state: &AppState, user: &User, finding: Uuid) -> Result<(), ApiError> {
    let (finding, document) = document_of(state, user, finding).await?;
    let failed = |e| internal("read the file", e);
    let size = state.file_service.stored_size(&document.file_path).await;
    let size = size.map_err(failed)?;
    let (FindingKind::Damaged, Some(size)) = (finding.kind, size) else {
        return Err(bad_request("There is no file to accept"));
    };
    let watch = Watch::default();
    let hash = files::sha256(&state.file_service, &document.file_path, size, &watch).await;
    let hash = hash.map_err(failed)?;
    let accepted = state.db.accept_file(document.id, &hash).await;
    accepted.map_err(|e| internal("accept the file", e))
}

/// Deletes files left over, as far as they still are.
pub async fn remove_left_over(state: &AppState, ids: &[Uuid]) -> Result<RemovedLeftOver, ApiError> {
    if ids.is_empty() || ids.len() > 1000 {
        return Err(bad_request("Name between 1 and 1000 files"));
    }
    let failed = |e| internal("delete the files left over", e);
    let files = state.db.left_over_paths(ids).await.map_err(failed)?;
    let known = owned(state).await.map_err(failed)?;
    let root = upload_directory(state);
    let (removed, kept) = tokio::task::spawn_blocking(move || {
        let (mut removed, mut kept) = (Vec::new(), 0);
        for (id, path) in files {
            match left_over::remove(&root, &path, &known) {
                Ok(()) => removed.push(id),
                Err(e) => {
                    warn!("Kept a file left over: {e:#}");
                    kept += 1;
                }
            }
        }
        (removed, kept)
    })
    .await
    .map_err(|e| failed(e.into()))?;
    state.db.forget_findings(&removed).await.map_err(failed)?;
    info!("Deleted {} files left over", removed.len());
    Ok(RemovedLeftOver {
        removed: removed.len() as i64,
        kept,
    })
}

/// Whether it is time for a check. One that failed is tried again the next day.
fn is_due(last: Option<&CheckRun>, every_days: u16, now: DateTime<Utc>) -> bool {
    let Some(last) = last else {
        return true;
    };
    let days = match last.state.as_str() {
        "running" => return false,
        "failed" => every_days.min(1),
        _ => every_days,
    };
    now - last.started_at >= chrono::Duration::days(days.into())
}

async fn check_when_due(state: &Arc<AppState>, every_days: u16) -> Result<()> {
    state.db.close_lost_library_checks().await?;
    let last = state.db.last_library_check().await?;
    if !is_due(last.as_ref(), every_days, Utc::now()) {
        return Ok(());
    }
    let run = state.db.begin_library_check(false).await?;
    let run = run.context("another check began at this moment")?;
    perform(state, &run).await;
    Ok(())
}

/// Checks the library every `LIBRARY_CHECK_DAYS`.
pub async fn run(state: Arc<AppState>) {
    let every_days = state.config.library.check_days;
    if every_days == 0 {
        return;
    }
    tokio::time::sleep(FIRST_LOOK).await;
    loop {
        if let Err(e) = check_when_due(&state, every_days).await {
            error!("No library check: {e:#}");
        }
        tokio::time::sleep(LOOK_EVERY).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(state: &str, days_ago: i64) -> CheckRun {
        CheckRun {
            id: Uuid::new_v4(),
            state: state.into(),
            read_everything: false,
            started_at: Utc::now() - chrono::Duration::days(days_ago),
            finished_at: None,
            files_total: 0,
            files_checked: 0,
            files_skipped: 0,
            bytes_read: 0,
            pictures_made: 0,
        }
    }

    #[test]
    fn a_check_is_due_after_the_days_set_and_sooner_after_a_failure() {
        let due = |run: Option<CheckRun>| is_due(run.as_ref(), 30, Utc::now());
        assert!(due(None));
        assert!(due(Some(run("finished", 30))));
        assert!(!due(Some(run("finished", 29))));
        assert!(!due(Some(run("stopped", 2))));
        assert!(due(Some(run("failed", 1))));
        assert!(!due(Some(run("failed", 0))));
        assert!(!due(Some(run("running", 40))));
    }
}
