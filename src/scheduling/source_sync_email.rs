//! Syncing a mailbox. A message is the unit here, not a file: it is downloaded once, its wanted
//! attachments are stored like the files of any other source, and only then is it remembered as
//! seen. A run that stops anywhere therefore starts again with the message it was at.

use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;

use anyhow::{anyhow, Result};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};
use uuid::Uuid;

use super::pipeline::IngestTarget;
use super::{FileOutcome, SourceSyncService, SyncOutcome};
use crate::{
    db::email_sources::{EmailSourceKeys, FailedMessage, SeenMessage},
    models::{
        EmailAfterImport, EmailSourceConfig, ErrorContext, ErrorSourceType, FileIngestionInfo,
        Source,
    },
    services::{
        documents::upload_options,
        email::{
            filter::{EmailFilter, LeftOut},
            mailbox::MessageHead,
            message::{read_attachments, Attachment, MessageInfo},
            EmailError, Mailbox, TimeLimits,
        },
        source_error_tracker::SourceErrorTracker,
        source_secrets,
        webdav::{SyncPhase, SyncProgress},
    },
    utils::{hash::to_hex, sync_cancelled::cancelled},
    AppState,
};

/// How many headers are asked for at once.
const HEADS_PER_REQUEST: usize = 100;

/// How often in a row a message may fail before it is left alone.
const MAX_ATTEMPTS: i32 = 5;

/// After this many messages in a row that broke the connection the server is given a rest.
const MAX_BREAKS_IN_A_ROW: usize = 3;

/// A message with several files may be this much larger than the largest file allowed. The upper
/// end is what the IMAP client can hold.
const MESSAGE_SIZE_FACTOR: u64 = 4;
const MAX_MESSAGE_BYTES: u64 = 400 * 1024 * 1024;

/// Why reading the mailbox stops.
#[derive(Debug)]
enum Stop {
    Cancelled,
    Mail(EmailError),
    Other(anyhow::Error),
}

impl From<EmailError> for Stop {
    fn from(error: EmailError) -> Self {
        Self::Mail(error)
    }
}

impl From<anyhow::Error> for Stop {
    fn from(error: anyhow::Error) -> Self {
        Self::Other(error)
    }
}

impl From<Stop> for anyhow::Error {
    fn from(stop: Stop) -> Self {
        match stop {
            Stop::Cancelled => cancelled("E-mail sync"),
            Stop::Mail(error) => error.into(),
            Stop::Other(error) => error,
        }
    }
}

type Step<T> = std::result::Result<T, Stop>;

/// The messages of one folder that are still to be read.
struct Waiting {
    folder: String,
    uid_validity: u32,
    heads: Vec<MessageHead>,
    /// Stored in an earlier run, but not yet marked as read or moved.
    to_finish: Vec<u32>,
}

impl SourceSyncService {
    pub(super) async fn sync_email_source(
        &self,
        source: &Source,
        enable_background_ocr: bool,
        cancellation_token: CancellationToken,
        progress: &Arc<SyncProgress>,
    ) -> Result<SyncOutcome> {
        let config = source_secrets::decrypt_config(
            &self.state,
            source.user_id,
            source.source_type,
            source.config.clone(),
        )
        .await?;
        let config: EmailSourceConfig =
            serde_json::from_value(config).map_err(|e| anyhow!("Invalid e-mail config: {}", e))?;
        if config.password.is_empty() {
            return Err(source_secrets::SecretUnreadable.into());
        }
        let limits = upload_options(&self.state, source.user_id)
            .await
            .map_err(|_| anyhow!("Failed to load the upload limits"))?;
        let max_file_bytes = limits.max_file_size_mb * 1024 * 1024;
        let run = EmailRun {
            state: &self.state,
            errors: SourceErrorTracker::new(self.state.db.clone()),
            filter: EmailFilter::new(&config, limits.extensions, max_file_bytes),
            max_message_bytes: (max_file_bytes * MESSAGE_SIZE_FACTOR).min(MAX_MESSAGE_BYTES),
            keys: source_keys(&config),
            target: IngestTarget {
                user_id: source.user_id,
                source_id: source.id,
                enable_background_ocr,
            },
            token: cancellation_token,
            progress,
            breaks_in_a_row: 0,
            stored_bytes: source.total_size_bytes,
            outcome: SyncOutcome {
                folders: config.watch_folders.len(),
                ..Default::default()
            },
            config,
        };
        run.run().await
    }
}

struct EmailRun<'a> {
    state: &'a Arc<AppState>,
    errors: SourceErrorTracker,
    config: EmailSourceConfig,
    keys: EmailSourceKeys,
    filter: EmailFilter,
    max_message_bytes: u64,
    target: IngestTarget,
    token: CancellationToken,
    progress: &'a Arc<SyncProgress>,
    breaks_in_a_row: usize,
    /// The size of everything the source has brought in, runs before this one included.
    stored_bytes: i64,
    outcome: SyncOutcome,
}

impl EmailRun<'_> {
    async fn run(mut self) -> Result<SyncOutcome> {
        let mut mailbox = match self.connect().await {
            Ok(mailbox) => mailbox,
            Err(Stop::Cancelled) => return Ok(self.stopped()),
            Err(stop) => return Err(stop.into()),
        };
        let read = self.read(&mut mailbox).await;
        self.show_pending(self.outcome.pending().max(0) as usize)
            .await;
        match read {
            Ok(()) => {}
            Err(Stop::Cancelled) => return Ok(self.stopped()),
            Err(stop) => return Err(stop.into()),
        }
        mailbox.close().await;
        info!(
            "E-mail sync finished for {}: {} attachments, {} stored, {} skipped, {} failed",
            self.target.source_id,
            self.outcome.discovered,
            self.outcome.processed,
            self.outcome.skipped,
            self.outcome.failed
        );
        Ok(self.outcome)
    }

    async fn read(&mut self, mailbox: &mut Mailbox) -> Step<()> {
        self.state
            .db
            .prepare_email_source(self.target.source_id, &self.keys)
            .await?;
        self.progress.set_phase(SyncPhase::DiscoveringFiles);
        let folders = self.config.watch_folders.clone();
        let mut waiting = Vec::new();
        for folder in &folders {
            match self.look_through(mailbox, folder).await {
                Ok(found) => waiting.push(found),
                Err(Stop::Mail(error)) if !error.ends_connection() => {
                    self.outcome.folders_failed += 1;
                    self.note_error(format!("folder {folder}: {error}"));
                }
                Err(stop) => return Err(stop),
            }
        }
        if waiting.is_empty() {
            let reason = self.outcome.first_error.clone().unwrap_or_default();
            return Err(anyhow!("No folder of the mailbox could be read: {reason}").into());
        }
        let count: usize = waiting.iter().map(|w| w.heads.len()).sum();
        self.progress.add_files_found(count);
        self.progress.set_phase(SyncPhase::ProcessingFiles);
        self.show_pending(count).await;
        let mut left = count;
        for folder in waiting {
            match self.read_folder(mailbox, folder, &mut left).await {
                Ok(()) => {}
                Err(Stop::Mail(error)) => {
                    // The messages that are left are not blamed for it: they are read next time.
                    self.outcome.discovered += left;
                    self.outcome.failed += left;
                    self.note_error(error.to_string());
                    break;
                }
                Err(stop) => return Err(stop),
            }
        }
        Ok(())
    }

    /// Finds the messages of a folder that are wanted and were not read yet.
    async fn look_through(&mut self, mailbox: &mut Mailbox, folder: &str) -> Step<Waiting> {
        self.progress.set_current_directory(folder);
        let read_only = self.config.after_import == EmailAfterImport::Nothing;
        let uid_validity = self
            .unless_stopped(mailbox.select(folder, read_only))
            .await?;
        let source_id = self.target.source_id;
        let db = &self.state.db;
        let first_day = db
            .open_email_folder(
                source_id,
                folder,
                uid_validity,
                self.first_day(),
                &self.keys,
            )
            .await?;
        let uids = self.unless_stopped(mailbox.uids_since(first_day)).await?;
        let seen = db.seen_email_uids(source_id, folder).await?;
        let failed = db.failed_email_messages(source_id, MAX_ATTEMPTS).await?;
        let (known, new): (Vec<u32>, Vec<u32>) =
            uids.into_iter().partition(|uid| seen.contains_key(uid));
        let mut found = Waiting {
            folder: folder.to_string(),
            uid_validity,
            heads: Vec::new(),
            to_finish: known.into_iter().filter(|uid| seen[uid]).collect(),
        };
        let new: Vec<u32> = new
            .into_iter()
            .filter(|uid| {
                failed.get(&message_path(folder, uid_validity, *uid)) != Some(&FailedMessage::Leave)
            })
            .collect();
        for uids in new.chunks(HEADS_PER_REQUEST) {
            let heads = self.read_heads(mailbox, &found, uids).await?;
            let wanted = self.wanted(folder, heads).await?;
            found.heads.extend(wanted);
        }
        Ok(found)
    }

    /// Reads headers, one message at a time when the server or the client stumbles over one of
    /// them.
    async fn read_heads(
        &mut self,
        mailbox: &mut Mailbox,
        folder: &Waiting,
        uids: &[u32],
    ) -> Step<Vec<MessageHead>> {
        let mut heads = match self.unless_stopped(mailbox.heads(uids)).await {
            Ok(heads) => heads,
            Err(Stop::Mail(EmailError::Unreadable)) => {
                self.reconnect(mailbox, folder).await?;
                Vec::new()
            }
            Err(stop) => return Err(stop),
        };
        let missing: Vec<u32> = uids
            .iter()
            .copied()
            .filter(|uid| !heads.iter().any(|head| head.uid == *uid))
            .collect();
        if missing.is_empty() {
            return Ok(heads);
        }
        for uid in self.unless_stopped(mailbox.present(&missing)).await? {
            match self.unless_stopped(mailbox.heads(&[uid])).await {
                Ok(one) if !one.is_empty() => heads.extend(one),
                Ok(_) => {
                    self.message_failed(folder, uid, EmailError::Refused.into())
                        .await
                }
                Err(Stop::Mail(error @ EmailError::Unreadable)) => {
                    self.message_failed(folder, uid, error.into()).await;
                    self.reconnect(mailbox, folder).await?;
                }
                Err(stop) => return Err(stop),
            }
        }
        Ok(heads)
    }

    /// Sorts out messages that were seen in another folder or that nobody asked for, and
    /// remembers them.
    async fn wanted(&self, folder: &str, heads: Vec<MessageHead>) -> Step<Vec<MessageHead>> {
        let source_id = self.target.source_id;
        let keys: Vec<String> = heads.iter().filter_map(message_key).collect();
        let known = self.state.db.seen_email_keys(source_id, &keys).await?;
        let (wanted, others): (Vec<_>, Vec<_>) = heads.into_iter().partition(|head| {
            !message_key(head).is_some_and(|key| known.contains(&key))
                && self.filter.wants_message(&head.info)
        });
        let others: Vec<SeenMessage> = others.iter().map(|head| seen(head, false)).collect();
        self.state
            .db
            .remember_email_messages(source_id, folder, &others)
            .await?;
        Ok(wanted)
    }

    async fn read_folder(
        &mut self,
        mailbox: &mut Mailbox,
        folder: Waiting,
        left: &mut usize,
    ) -> Step<()> {
        self.progress.set_current_directory(&folder.folder);
        if folder.heads.is_empty() && folder.to_finish.is_empty() {
            return Ok(());
        }
        self.reopen(mailbox, &folder).await?;
        for uid in &folder.to_finish {
            self.finish(mailbox, &folder, *uid).await?;
        }
        for head in &folder.heads {
            self.read_message(mailbox, &folder, head).await?;
            *left -= 1;
            self.progress.add_files_processed(1, head.size);
        }
        Ok(())
    }

    /// Reads one message. An error means that the whole run cannot go on; a message that cannot
    /// be read is recorded instead.
    async fn read_message(
        &mut self,
        mailbox: &mut Mailbox,
        folder: &Waiting,
        head: &MessageHead,
    ) -> Step<()> {
        if head.size > self.max_message_bytes {
            let error = anyhow!(
                "The message is too large to read: {} MB",
                head.size / (1024 * 1024)
            );
            self.message_failed(folder, head.uid, error).await;
            return Ok(());
        }
        let raw = match self.download(mailbox, folder, head.uid).await? {
            Ok(Some(raw)) => raw,
            // Moved or deleted since the folder was looked through.
            Ok(None) => return Ok(()),
            Err(error) => {
                self.message_failed(folder, head.uid, error.into()).await;
                return Ok(());
            }
        };
        let files = tokio::task::spawn_blocking(move || read_attachments(&raw))
            .await
            .map_err(anyhow::Error::from)?;
        let stored = match files {
            Ok(files) => self.store(folder, head, files).await?,
            Err(error) => Err(error.into()),
        };
        let took_something = match stored {
            Ok(count) => count > 0,
            Err(error) => {
                self.message_failed(folder, head.uid, error).await;
                return Ok(());
            }
        };
        let to_finish = took_something && self.config.after_import != EmailAfterImport::Nothing;
        let source_id = self.target.source_id;
        self.state
            .db
            .remember_email_messages(source_id, &folder.folder, &[seen(head, to_finish)])
            .await?;
        self.message_read(folder, head.uid).await?;
        if to_finish {
            self.finish(mailbox, folder, head.uid).await?;
        }
        Ok(())
    }

    /// Downloads a message, a second time over a new connection when the first one breaks off.
    /// The inner error concerns only this message.
    async fn download(
        &mut self,
        mailbox: &mut Mailbox,
        folder: &Waiting,
        uid: u32,
    ) -> Step<std::result::Result<Option<Vec<u8>>, EmailError>> {
        let first = self.unless_stopped(mailbox.message(uid)).await;
        let Err(Stop::Mail(error)) = first else {
            self.breaks_in_a_row = 0;
            return first.map(Ok);
        };
        if !error.ends_connection() {
            return Ok(Err(error));
        }
        self.reconnect(mailbox, folder).await?;
        match self.unless_stopped(mailbox.message(uid)).await {
            Err(Stop::Mail(error)) => {
                if error.ends_connection() {
                    self.breaks_in_a_row += 1;
                    if self.breaks_in_a_row >= MAX_BREAKS_IN_A_ROW {
                        return Err(Stop::Mail(error));
                    }
                    self.reconnect(mailbox, folder).await?;
                }
                Ok(Err(error))
            }
            second => second.map(Ok),
        }
    }

    /// Stores the wanted files of a message and tells how many there were, those the library
    /// already had included. The inner error is that of the first file that failed.
    async fn store(
        &mut self,
        folder: &Waiting,
        head: &MessageHead,
        files: Vec<Attachment>,
    ) -> Step<Result<usize>> {
        let mut taken = 0;
        let mut names = HashMap::new();
        for file in files {
            match self.filter.check(&file) {
                Ok(()) => {}
                Err(LeftOut::TooLarge) => {
                    self.outcome.skip_oversized();
                    continue;
                }
                Err(_) => continue,
            }
            if self.token.is_cancelled() {
                return Err(Stop::Cancelled);
            }
            if !file.complete {
                return Ok(Err(anyhow!("An attachment of the message is incomplete")));
            }
            self.progress.set_current_file(Some(&file.name));
            let info = file_info(&folder.folder, head, &file, &mut names);
            let result =
                SourceSyncService::ingest_file(self.state, self.target, &info, file.data).await;
            let outcome = match result {
                Ok(outcome) => outcome,
                Err(error) => return Ok(Err(error)),
            };
            taken += 1;
            self.outcome.discovered += 1;
            self.outcome.total_size_bytes += info.size;
            match outcome {
                FileOutcome::Ingested => {
                    self.outcome.processed += 1;
                    self.stored_bytes += info.size;
                }
                FileOutcome::Skipped | FileOutcome::Unchanged => self.outcome.skipped += 1,
            }
        }
        Ok(Ok(taken))
    }

    /// Marks a message as read or moves it, as the source is set. When that fails it stays noted
    /// for the next run.
    async fn finish(&mut self, mailbox: &mut Mailbox, folder: &Waiting, uid: u32) -> Step<()> {
        let result = match (self.config.after_import, &self.config.move_to_folder) {
            (EmailAfterImport::MarkRead, _) => self.unless_stopped(mailbox.mark_read(uid)).await,
            (EmailAfterImport::Move, Some(target)) => {
                self.unless_stopped(mailbox.move_to(uid, target)).await
            }
            _ => Ok(()),
        };
        match result {
            Ok(()) => {
                let source_id = self.target.source_id;
                self.state
                    .db
                    .finish_email_message(source_id, &folder.folder, uid)
                    .await?;
            }
            Err(Stop::Mail(error)) => {
                self.outcome.not_finished += 1;
                self.note_error(error.to_string());
                if error.ends_connection() {
                    self.reconnect(mailbox, folder).await?;
                }
            }
            Err(stop) => return Err(stop),
        }
        Ok(())
    }

    async fn connect(&self) -> Step<Mailbox> {
        let opening = Mailbox::open(&self.config, &self.config.password, TimeLimits::default());
        self.unless_stopped(opening).await
    }

    async fn reconnect(&self, mailbox: &mut Mailbox, folder: &Waiting) -> Step<()> {
        info!(
            "Connecting again to the mail server of source {}",
            self.target.source_id
        );
        *mailbox = self.connect().await?;
        self.reopen(mailbox, folder).await
    }

    async fn reopen(&self, mailbox: &mut Mailbox, folder: &Waiting) -> Step<()> {
        let read_only = self.config.after_import == EmailAfterImport::Nothing;
        let opening = mailbox.select(&folder.folder, read_only);
        if self.unless_stopped(opening).await? == folder.uid_validity {
            Ok(())
        } else {
            Err(anyhow!("The mail server numbered its messages anew during the sync").into())
        }
    }

    async fn unless_stopped<T>(
        &self,
        action: impl Future<Output = std::result::Result<T, EmailError>>,
    ) -> Step<T> {
        tokio::select! {
            biased;
            _ = self.token.cancelled() => Err(Stop::Cancelled),
            result = action => result.map_err(Stop::Mail),
        }
    }

    async fn message_failed(&mut self, folder: &Waiting, uid: u32, error: anyhow::Error) {
        self.outcome.discovered += 1;
        self.outcome.failed += 1;
        let path = message_path(&folder.folder, folder.uid_validity, uid);
        self.note_error(format!("{path}: {error:#}"));
        let context = ErrorContext::new(path.clone())
            .with_source_id(self.target.source_id)
            .with_operation("read_message".to_string());
        let recorded = self.errors.track_error(
            self.target.user_id,
            ErrorSourceType::Email,
            Some(self.target.source_id),
            &path,
            &error,
            context,
        );
        if let Err(e) = recorded.await {
            warn!("A message that could not be read was not recorded: {e}");
        }
    }

    async fn message_read(&self, folder: &Waiting, uid: u32) -> Result<()> {
        let path = message_path(&folder.folder, folder.uid_validity, uid);
        self.errors
            .mark_success(
                self.target.user_id,
                ErrorSourceType::Email,
                Some(self.target.source_id),
                &path,
            )
            .await
    }

    fn note_error(&mut self, message: String) {
        self.progress.add_error(&message);
        self.outcome.record_error(message);
    }

    async fn show_pending(&self, count: usize) {
        let update = self.state.db.update_source_sync_stats(
            self.target.source_id,
            count as i64,
            self.stored_bytes,
        );
        if let Err(e) = update.await {
            warn!("Failed to update sync stats: {e}");
        }
    }

    fn first_day(&self) -> Option<NaiveDate> {
        let days = i64::from(self.config.max_age_days);
        (days > 0).then(|| (Utc::now() - Duration::days(days)).date_naive())
    }

    fn stopped(mut self) -> SyncOutcome {
        info!(
            "E-mail sync stopped for {} after {} attachments",
            self.target.source_id, self.outcome.processed
        );
        self.outcome.cancelled = true;
        self.outcome
    }
}

/// Hashes, because only a difference matters and the settings are kept elsewhere.
fn source_keys(config: &EmailSourceConfig) -> EmailSourceKeys {
    let hash = |value: serde_json::Value| {
        use sha2::{Digest, Sha256};
        to_hex(&Sha256::digest(value.to_string().as_bytes()))
    };
    EmailSourceKeys {
        mailbox: hash(serde_json::json!([
            config.host.trim().to_lowercase(),
            config.username.trim(),
            config.max_age_days,
        ])),
        filter: hash(serde_json::json!([
            config.from_contains,
            config.subject_contains,
            config.file_patterns,
            config.exclude_patterns,
            config.min_image_kb,
            config.inline_images,
        ])),
    }
}

/// The size is part of the key because some programs send every message with the same ID.
fn message_key(head: &MessageHead) -> Option<String> {
    use sha2::{Digest, Sha256};
    let id = head.info.message_id.as_ref()?;
    Some(to_hex(&Sha256::digest(
        format!("{id}\n{}", head.size).as_bytes(),
    )))
}

fn seen(head: &MessageHead, to_finish: bool) -> SeenMessage {
    SeenMessage {
        uid: head.uid,
        key: message_key(head),
        to_finish,
    }
}

/// Names a message as an IMAP URL does (RFC 5092).
fn message_path(folder: &str, uid_validity: u32, uid: u32) -> String {
    format!("{folder};UIDVALIDITY={uid_validity}/;UID={uid}")
}

/// When the message was sent, unless that cannot be: then when it was received.
fn sent_at(head: &MessageHead) -> Option<DateTime<Utc>> {
    let received = head.received_at.unwrap_or_else(Utc::now);
    let is_possible =
        |date: &DateTime<Utc>| date.timestamp() > 0 && *date <= received + Duration::days(1);
    head.info.date.filter(is_possible).or(head.received_at)
}

/// Where a file came from, as a path a person can read:
/// `INBOX/2026-12-01 Hóa đơn tháng 11/HD123.pdf`.
fn file_info(
    folder: &str,
    head: &MessageHead,
    file: &Attachment,
    names: &mut HashMap<String, usize>,
) -> FileIngestionInfo {
    let sent_at = sent_at(head);
    let day = sent_at.map(|date| date.date_naive().to_string());
    let subject: String = head
        .info
        .subject
        .replace('/', "-")
        .chars()
        .take(80)
        .collect();
    let message = [day.unwrap_or_default(), subject].join(" ");
    let count = names.entry(file.name.clone()).or_insert(0);
    *count += 1;
    let name = match *count {
        1 => file.name.clone(),
        n => match file.name.rsplit_once('.') {
            Some((stem, extension)) => format!("{stem} ({n}).{extension}"),
            None => format!("{} ({n})", file.name),
        },
    };
    let path = format!("{folder}/{}/{name}", message.trim());
    let extension = file.name.rsplit_once('.').map_or("", |(_, e)| e);
    FileIngestionInfo {
        relative_path: path.clone(),
        full_path: path.clone(),
        #[allow(deprecated)]
        path,
        name: file.name.clone(),
        size: file.data.len() as i64,
        mime_type: crate::utils::file_types::mime_type_of(&extension.to_lowercase()).to_string(),
        last_modified: sent_at,
        etag: String::new(),
        is_directory: false,
        created_at: None,
        permissions: None,
        owner: None,
        group: None,
        metadata: Some(metadata(folder, &head.info, sent_at)),
    }
}

fn metadata(folder: &str, info: &MessageInfo, sent_at: Option<DateTime<Utc>>) -> serde_json::Value {
    let mut fields = serde_json::Map::new();
    let mut add = |key: &str, value: &str| {
        if !value.is_empty() {
            fields.insert(key.to_string(), value.into());
        }
    };
    add("email_sender", &info.from_name);
    add("email_address", &info.from_address);
    add("email_subject", &info.subject);
    add(
        "email_date",
        &sent_at.map(|d| d.to_rfc3339()).unwrap_or_default(),
    );
    add("email_folder", folder);
    add(
        "email_message_id",
        info.message_id.as_deref().unwrap_or_default(),
    );
    serde_json::Value::Object(fields)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head(subject: &str, sent: Option<&str>, received: &str) -> MessageHead {
        let date = |text: &str| text.parse::<DateTime<Utc>>().unwrap();
        MessageHead {
            uid: 7,
            size: 1000,
            received_at: Some(date(received)),
            info: MessageInfo {
                from_name: "Điện lực".into(),
                from_address: "hoadon@example.com".into(),
                subject: subject.into(),
                date: sent.map(date),
                message_id: Some("a@example.com".into()),
            },
        }
    }

    fn pdf() -> Attachment {
        Attachment {
            name: "HD.pdf".into(),
            mime_type: "application/octet-stream".into(),
            data: b"%PDF".to_vec(),
            shown_in_text: false,
            complete: true,
        }
    }

    #[test]
    fn a_file_knows_the_message_it_came_with() {
        let head = head(
            "Hóa đơn 11/2026",
            Some("2026-12-01T02:30:00Z"),
            "2026-12-01T02:31:00Z",
        );
        let mut names = HashMap::new();
        let info = file_info("INBOX", &head, &pdf(), &mut names);
        assert_eq!(
            info.relative_path,
            "INBOX/2026-12-01 Hóa đơn 11-2026/HD.pdf"
        );
        assert_eq!(info.mime_type, "application/pdf");
        assert_eq!(info.last_modified, head.info.date);
        let metadata = info.metadata.unwrap();
        assert_eq!(metadata["email_sender"], "Điện lực");
        assert_eq!(metadata["email_message_id"], "a@example.com");

        let second = file_info("INBOX", &head, &pdf(), &mut names);
        assert_eq!(second.name, "HD.pdf");
        assert!(second.relative_path.ends_with("/HD (2).pdf"));
    }

    #[test]
    fn an_impossible_date_gives_way_to_the_day_of_arrival() {
        let received = "2026-12-01T02:31:00Z";
        for sent in [
            Some("2036-01-01T00:00:00Z"),
            Some("1969-01-01T00:00:00Z"),
            None,
        ] {
            let head = head("", sent, received);
            assert_eq!(sent_at(&head), head.received_at);
        }
    }

    #[test]
    fn a_message_is_known_by_its_id_and_size() {
        let one = head("a", None, "2026-12-01T02:31:00Z");
        let mut other = one.clone();
        other.uid = 99;
        assert_eq!(message_key(&one), message_key(&other));
        other.size += 1;
        assert_ne!(message_key(&one), message_key(&other));
        other.info.message_id = None;
        assert_eq!(message_key(&other), None);
    }

    #[test]
    fn only_what_is_looked_for_changes_the_keys() {
        let config = EmailSourceConfig::default();
        let keys = |change: fn(&mut EmailSourceConfig)| {
            let mut changed = config.clone();
            change(&mut changed);
            let (old, new) = (source_keys(&config), source_keys(&changed));
            (old.mailbox == new.mailbox, old.filter == new.filter)
        };
        assert_eq!(keys(|c| c.sync_interval_minutes = 99), (true, true));
        assert_eq!(keys(|c| c.password = "new".into()), (true, true));
        assert_eq!(keys(|c| c.inline_images = true), (true, false));
        assert_eq!(keys(|c| c.max_age_days = 0), (false, true));
        assert_eq!(keys(|c| c.username = "b".into()), (false, true));
    }
}
