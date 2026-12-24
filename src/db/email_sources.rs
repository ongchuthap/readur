//! Which messages of a mailbox were already looked at.

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use chrono::NaiveDate;
use uuid::Uuid;

use super::sanitize::ToDb;
use super::Database;

/// What a source looks for, and where. When it changes, messages are looked at again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmailSourceKeys {
    pub mailbox: String,
    pub filter: String,
}

/// A message that was looked at.
#[derive(Debug, Clone)]
pub struct SeenMessage {
    pub uid: u32,
    /// Finds the message again after it was moved; `None` when it has no Message-ID.
    pub key: Option<String>,
    /// It still has to be marked as read or moved.
    pub to_finish: bool,
}

/// What an earlier failure to read a message means for the next run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailedMessage {
    TryAgain,
    /// It is too early, it failed too often, or the user excluded it.
    Leave,
}

impl Database {
    /// Forgets what was seen under other keys. Called once at the start of a run.
    pub async fn prepare_email_source(
        &self,
        source_id: Uuid,
        keys: &EmailSourceKeys,
    ) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("DELETE FROM email_folders WHERE source_id = $1 AND mailbox_key <> $2")
            .bind(source_id)
            .bind(&keys.mailbox)
            .execute(&mut *tx)
            .await?;
        // A folder that is gone here takes its messages with it; a changed filter all of them.
        sqlx::query(
            "DELETE FROM email_messages m WHERE source_id = $1
             AND (EXISTS (SELECT 1 FROM email_folders f WHERE f.source_id = $1 AND f.filter_key <> $2)
                  OR NOT EXISTS (SELECT 1 FROM email_folders f WHERE f.source_id = $1))",
        )
        .bind(source_id)
        .bind(&keys.filter)
        .execute(&mut *tx)
        .await?;
        sqlx::query("UPDATE email_folders SET filter_key = $2 WHERE source_id = $1")
            .bind(source_id)
            .bind(&keys.filter)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// The first day from which a folder is read: `first_day` when it is new, else the day set
    /// when it was. When the server has numbered its messages anew the known numbers are dropped.
    pub async fn open_email_folder(
        &self,
        source_id: Uuid,
        folder: &str,
        uid_validity: u32,
        first_day: Option<NaiveDate>,
        keys: &EmailSourceKeys,
    ) -> Result<Option<NaiveDate>> {
        let mut tx = self.pool.begin().await?;
        let known: Option<(i64, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT uid_validity, first_day FROM email_folders WHERE source_id = $1 AND folder = $2",
        )
        .bind(source_id)
        .bind(folder.for_db())
        .fetch_optional(&mut *tx)
        .await?;
        if known.is_some_and(|(validity, _)| validity != i64::from(uid_validity)) {
            sqlx::query(
                "UPDATE email_messages SET uid = NULL WHERE source_id = $1 AND folder = $2",
            )
            .bind(source_id)
            .bind(folder.for_db())
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query(
            "INSERT INTO email_folders (source_id, folder, uid_validity, first_day, mailbox_key, filter_key)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (source_id, folder) DO UPDATE SET uid_validity = EXCLUDED.uid_validity",
        )
        .bind(source_id)
        .bind(folder.for_db())
        .bind(i64::from(uid_validity))
        .bind(first_day)
        .bind(&keys.mailbox)
        .bind(&keys.filter)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(known.map_or(first_day, |(_, day)| day))
    }

    /// The messages of a folder that were seen; the value tells whether one is to be finished.
    pub async fn seen_email_uids(
        &self,
        source_id: Uuid,
        folder: &str,
    ) -> Result<HashMap<u32, bool>> {
        let rows: Vec<(i64, bool)> = sqlx::query_as(
            "SELECT uid, to_finish FROM email_messages
             WHERE source_id = $1 AND folder = $2 AND uid IS NOT NULL",
        )
        .bind(source_id)
        .bind(folder.for_db())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|(uid, to_finish)| Some((u32::try_from(uid).ok()?, to_finish)))
            .collect())
    }

    /// Which of these keys belong to a message seen in any folder of the source.
    pub async fn seen_email_keys(
        &self,
        source_id: Uuid,
        keys: &[String],
    ) -> Result<HashSet<String>> {
        let seen: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT message_key FROM email_messages
             WHERE source_id = $1 AND message_key = ANY($2)",
        )
        .bind(source_id)
        .bind(keys)
        .fetch_all(&self.pool)
        .await?;
        Ok(seen.into_iter().collect())
    }

    pub async fn remember_email_messages(
        &self,
        source_id: Uuid,
        folder: &str,
        messages: &[SeenMessage],
    ) -> Result<()> {
        let uids: Vec<i64> = messages.iter().map(|m| i64::from(m.uid)).collect();
        let keys: Vec<Option<String>> = messages.iter().map(|m| m.key.clone()).collect();
        let to_finish: Vec<bool> = messages.iter().map(|m| m.to_finish).collect();
        sqlx::query(
            "INSERT INTO email_messages (source_id, folder, uid, message_key, to_finish)
             SELECT $1, $2, * FROM UNNEST($3::bigint[], $4::text[], $5::boolean[])
             ON CONFLICT (source_id, folder, uid) DO UPDATE SET to_finish = EXCLUDED.to_finish",
        )
        .bind(source_id)
        .bind(folder.for_db())
        .bind(&uids)
        .bind(&keys)
        .bind(&to_finish)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn finish_email_message(
        &self,
        source_id: Uuid,
        folder: &str,
        uid: u32,
    ) -> Result<()> {
        sqlx::query(
            "UPDATE email_messages SET to_finish = FALSE
             WHERE source_id = $1 AND folder = $2 AND uid = $3",
        )
        .bind(source_id)
        .bind(folder.for_db())
        .bind(i64::from(uid))
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The messages that could not be read, by the path they were recorded under
    /// (`source_scan_failures`). After `max_attempts` in a row one is left alone until the user
    /// asks for another try.
    pub async fn failed_email_messages(
        &self,
        source_id: Uuid,
        max_attempts: i32,
    ) -> Result<HashMap<String, FailedMessage>> {
        let rows: Vec<(String, bool)> = sqlx::query_as(
            "SELECT resource_path,
                    user_excluded OR consecutive_failures >= $2 OR COALESCE(next_retry_at > NOW(), FALSE)
             FROM source_scan_failures WHERE source_id = $1 AND NOT resolved",
        )
        .bind(source_id)
        .bind(max_attempts)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(path, leave)| {
                let next = if leave {
                    FailedMessage::Leave
                } else {
                    FailedMessage::TryAgain
                };
                (path, next)
            })
            .collect())
    }
}
