//! Applies rules in the background, to each document once.

use std::sync::LazyLock;
use std::time::Duration;

use tokio::sync::Notify;
use tracing::{error, info, warn};

use crate::db::rules::{ActiveRule, Applied};
use crate::db::Database;
use crate::models::CreateNotification;

const EVERY: Duration = Duration::from_secs(30);
/// Documents of one rule at a time.
const BATCH: i64 = 200;
/// More documents than this in one batch are told of in one notification.
const TOLD_ONE_BY_ONE: usize = 5;

static WAKE: LazyLock<Notify> = LazyLock::new(Notify::new);

/// Has the rules looked at now rather than at the next turn.
pub fn wake() {
    WAKE.notify_one();
}

pub async fn run(db: Database) {
    loop {
        if let Err(e) = apply_due(&db).await {
            error!("Rules: {e:#}");
        }
        tokio::select! {
            () = tokio::time::sleep(EVERY) => {}
            () = WAKE.notified() => {}
        }
    }
}

/// Applies every rule at work to the documents it is still to be applied to; returns how often.
pub async fn apply_due(db: &Database) -> anyhow::Result<usize> {
    let mut applied = 0;
    for rule in db.active_rules().await? {
        // One that fails, say for a search too complex, does not stop the others.
        match apply(db, &rule).await {
            Ok(0) => {}
            Ok(count) => {
                info!("Rule {} applied to {count} documents", rule.id);
                applied += count;
            }
            Err(e) => warn!("Rule {} not applied: {e:#}", rule.id),
        }
    }
    Ok(applied)
}

async fn apply(db: &Database, rule: &ActiveRule) -> anyhow::Result<usize> {
    let mut count = 0;
    loop {
        let due = db.due_for_rule(rule, BATCH).await?;
        if due.is_empty() {
            db.finish_redo(rule).await?;
            return Ok(count);
        }
        let done = db.apply_rule(rule, &due).await?;
        count += done.len();
        if rule.actions.notify {
            for notification in notifications(rule, &done) {
                db.create_notification(rule.user_id, &notification).await?;
            }
        }
        if done.is_empty() {
            // They were deleted meanwhile.
            return Ok(count);
        }
    }
}

fn notifications(rule: &ActiveRule, documents: &[Applied]) -> Vec<CreateNotification> {
    let notification = |title, message, action_url| CreateNotification {
        notification_type: "info".into(),
        title,
        message,
        action_url,
        metadata: serde_json::to_value([rule.id]).ok(),
    };
    if documents.len() > TOLD_ONE_BY_ONE {
        return vec![notification(
            format!("{} tài liệu khớp luật “{}”", documents.len(), rule.name),
            documents
                .iter()
                .take(TOLD_ONE_BY_ONE)
                .map(|d| d.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
                + "…",
            Some("/settings/rules".into()),
        )];
    }
    let one = |d: &Applied| {
        let title = match d.due_date {
            Some(day) => format!("Đến hạn {}: {}", day.format("%d/%m/%Y"), d.name),
            None => d.name.clone(),
        };
        let link = format!("/documents/{}", d.document_id);
        notification(title, format!("Luật “{}”", rule.name), Some(link))
    };
    documents.iter().map(one).collect()
}
