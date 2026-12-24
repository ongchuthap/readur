//! Reads documents for names in the background: all of them once after an upgrade, and again
//! those a new name may be in.

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Context;
use tracing::{error, info, warn};

use crate::db::linking::Batch;
use crate::db::Database;

const IDLE: Duration = Duration::from_secs(5);
/// Documents at a time. What is left after a restart is still marked in the database.
const BATCH: i64 = 20;
/// New names looked for at a time.
const NAMES: i64 = 50;
/// Never more than this between two batches.
const LONGEST_REST: Duration = Duration::from_secs(5);

pub async fn run(db: Database) {
    match db.mark_outdated_readings().await {
        Ok(0) => {}
        Ok(count) => info!("{count} documents are read again with newer rules"),
        Err(e) => error!("Reading of names: {e:#}"),
    }
    loop {
        let pause = turn(&db).await.unwrap_or_else(|e| {
            error!("Reading of names: {e:#}");
            IDLE
        });
        tokio::time::sleep(pause).await;
    }
}

/// Reads what is due or, when nothing is, renews what the diagrams are drawn from.
async fn turn(db: &Database) -> anyhow::Result<Duration> {
    if let Some(pause) = look(db).await? {
        return Ok(pause);
    }
    db.renew_networks()
        .await
        .context("Who is linked with whom")?;
    Ok(IDLE)
}

/// Reads the documents that are due, a batch at most. Returns how long to rest before the next,
/// `None` when nothing is due: as long as it worked, so that it takes half a processor at most.
pub async fn look(db: &Database) -> anyhow::Result<Option<Duration>> {
    let started = Instant::now();
    let names = db.sweep_new_names(NAMES).await?;
    let due = db.claim_due_readings(BATCH).await?;
    if due.is_empty() && names == 0 {
        db.drop_unused_tentative().await?;
        return Ok(None);
    }
    let mut batch = Batch::default();
    for (document, user, what) in due {
        let known = batch.known(db, user).await?;
        let read = if what == "read" {
            db.read_document_names(document, Some(Arc::clone(&known)))
                .await
        } else {
            db.settle_document_among(document, Some(&*known)).await
        };
        if let Err(e) = read {
            warn!("Reading the names of document {document} failed: {e:#}");
        }
    }
    Ok(Some(started.elapsed().min(LONGEST_REST)))
}
