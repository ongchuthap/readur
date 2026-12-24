//! Learns labels in the background when enough of them changed, and gives new documents the
//! labels it is sure of, for users who want that.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use tracing::{error, info, warn};
use uuid::Uuid;

use crate::db::label_learning::{Beginning, Library};
use crate::db::Database;
use crate::learning::features::{count, Sparse};
use crate::learning::labels::{learn, Tested, Trust};
use crate::learning::model::Model;
use crate::models::label_learning::LabelMode;

const IDLE: Duration = Duration::from_secs(5);
/// Looking whether labels changed counts them all, so it is not done at every turn.
const TURNS_BETWEEN_COUNTS: u32 = 12;
/// Documents learned from, which bounds both time and memory.
const MOST_DOCUMENTS: i64 = 5_000;
/// Documents whose text is in memory at the same time.
const BATCH: usize = 50;

pub async fn run(db: Database) {
    if let Err(e) = db.resume_label_learning().await {
        error!("Learning of labels: {e:#}");
    }
    let mut turn = 0u32;
    loop {
        let count_changes = turn.is_multiple_of(TURNS_BETWEEN_COUNTS);
        if let Err(e) = look(&db, count_changes).await {
            error!("Learning of labels: {e:#}");
        }
        turn = turn.wrapping_add(1);
        tokio::time::sleep(IDLE).await;
    }
}

/// Learns for whoever it is time to and labels the documents that are waiting.
pub async fn look(db: &Database, count_changes: bool) -> anyhow::Result<()> {
    let mut users = db.wanted_label_learning().await?;
    if count_changes {
        let due = db.due_label_learning().await?;
        let new = due.into_iter().filter(|id| !users.contains(id));
        users.extend(new.collect::<Vec<_>>());
    }
    for user_id in users {
        learn_for(db, user_id).await?;
    }
    while label_waiting(db).await? {}
    Ok(())
}

/// Learns the labels of one user from scratch.
pub async fn learn_for(db: &Database, user_id: Uuid) -> anyhow::Result<()> {
    let beginning = db.begin_label_learning(user_id).await?;
    match learned(db, user_id, beginning).await {
        Ok(tested) => {
            let known = tested.iter().filter(|t| t.trust >= Trust::Suggests).count();
            info!("Learned {known} of {} labels in use", tested.len());
            Ok(())
        }
        Err(e) => {
            db.end_label_learning(user_id, beginning, None).await?;
            Err(e)
        }
    }
}

async fn learned(
    db: &Database,
    user_id: Uuid,
    beginning: Beginning,
) -> anyhow::Result<Vec<Tested>> {
    let library = db.label_library(user_id, MOST_DOCUMENTS).await?;
    let counts = counts(db, user_id, &library.documents).await?;
    let documents = library.documents.len();
    let (model, tested) = tokio::task::spawn_blocking(move || {
        let Library {
            labelled, lessons, ..
        } = library;
        let (model, tested) = learn(counts, &labelled, &lessons);
        anyhow::Ok((model.to_bytes()?, tested))
    })
    .await??;
    db.end_label_learning(user_id, beginning, Some((&model, &tested, documents)))
        .await?;
    Ok(tested)
}

/// The words of every document, in the order asked for. Their texts are never all in memory.
async fn counts(db: &Database, user_id: Uuid, ids: &[Uuid]) -> anyhow::Result<Vec<Sparse>> {
    let mut all = Vec::with_capacity(ids.len());
    for batch in ids.chunks(BATCH) {
        let papers = db.label_papers(user_id, batch).await?;
        let counted = tokio::task::spawn_blocking(move || {
            let counted = papers.iter().map(|(id, paper)| (*id, count(paper)));
            counted.collect::<HashMap<Uuid, Sparse>>()
        });
        let mut counted = counted.await?;
        all.extend(batch.iter().map(|id| {
            let mut words = counted.remove(id).unwrap_or_default();
            words.shrink_to_fit();
            words
        }));
    }
    Ok(all)
}

/// Labels the documents that have waited longest, a batch at most. False when none waits.
async fn label_waiting(db: &Database) -> anyhow::Result<bool> {
    let waiting = db.waiting_label_checks(BATCH as i64).await?;
    let mut models: HashMap<Uuid, Option<Arc<Model>>> = HashMap::new();
    for (document_id, user_id, since) in &waiting {
        let model = match models.get(user_id) {
            Some(model) => model.clone(),
            None => {
                let model = applied_model(db, *user_id).await?;
                models.insert(*user_id, model.clone());
                model
            }
        };
        if let Some(model) = model {
            if let Err(e) = label(db, *user_id, *document_id, model).await {
                warn!("Document {document_id} not labelled: {e:#}");
            }
        }
        db.end_label_check(*document_id, *since).await?;
    }
    Ok(!waiting.is_empty())
}

/// The model of a user who wants documents labelled without being asked.
async fn applied_model(db: &Database, user_id: Uuid) -> anyhow::Result<Option<Arc<Model>>> {
    if db.label_mode(user_id).await? != LabelMode::Apply {
        return Ok(None);
    }
    let Some(bytes) = db.label_model(user_id).await? else {
        return Ok(None);
    };
    let model = tokio::task::spawn_blocking(move || Model::from_bytes(&bytes));
    Ok(model.await?.map(Arc::new))
}

async fn label(
    db: &Database,
    user_id: Uuid,
    document_id: Uuid,
    model: Arc<Model>,
) -> anyhow::Result<()> {
    let papers = db.label_papers(user_id, &[document_id]).await?;
    for (_, paper) in papers {
        let judged = {
            let model = Arc::clone(&model);
            tokio::task::spawn_blocking(move || model.suggest(&paper)).await?
        };
        let given = db
            .give_learned_labels(user_id, document_id, &judged)
            .await?;
        if given > 0 {
            info!("Document {document_id} got {given} learned labels");
        }
    }
    Ok(())
}
