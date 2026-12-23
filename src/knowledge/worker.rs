//! Drains the analysis queue with the active provider.

use std::time::Duration;

use tracing::{error, info, warn};
use uuid::Uuid;

use super::{analysis, extraction, naming, privacy, provider};
use crate::db::ai::{AnalysisFailure, AnalysisJob, AnalysisResult};
use crate::db::knowledge::FoundEntity;
use crate::db::Database;
use crate::models::knowledge::AiProvider;
use crate::models::label::CreateLabel;
use crate::parties::facts::Proposal;

/// How long to wait when nothing is due, and when no provider is active.
const IDLE: Duration = Duration::from_secs(2);
const OFF: Duration = Duration::from_secs(10);

/// Colours given to labels created for suggested tags, picked by name.
const TAG_COLORS: [&str; 8] = [
    "#0969da", "#1a7f37", "#6f42c1", "#d73a49", "#f66a0a", "#0a7ea4", "#9a6700", "#bf3989",
];

/// Runs forever, analysing documents as they become due.
pub async fn run(db: Database) {
    loop {
        let pause = match drain_once(&db).await {
            Ok(Some(0)) => IDLE,
            Ok(Some(_)) => continue,
            Ok(None) => OFF,
            Err(e) => {
                error!("Analysis queue: {e:#}");
                OFF
            }
        };
        tokio::time::sleep(pause).await;
    }
}

/// Analyses one batch of due documents; returns how many, or `None` when no provider is active.
pub async fn drain_once(db: &Database) -> anyhow::Result<Option<usize>> {
    let Some(provider) = db.active_ai_provider().await? else {
        return Ok(None);
    };
    let jobs = db
        .claim_analysis_jobs(i64::from(provider.concurrency))
        .await?;
    let count = jobs.len();
    futures::future::join_all(jobs.iter().map(|job| process(db, &provider, job))).await;
    Ok(Some(count))
}

async fn process(db: &Database, provider: &AiProvider, job: &AnalysisJob) {
    let written = match analyse(db, provider, job).await {
        Ok(result) => db.complete_analysis(job, &result).await.map(|stored| {
            if stored {
                info!(
                    "Analysed document {} with {}",
                    job.document_id, provider.model
                );
            }
        }),
        Err((message, failure)) => {
            warn!("Analysis of document {} failed: {message}", job.document_id);
            db.fail_analysis(job, &message, failure).await
        }
    };
    if let Err(e) = written {
        // The claim expires and the job is tried again.
        error!(
            "Outcome of analysing document {} not stored: {e:#}",
            job.document_id
        );
    }
}

async fn analyse(
    db: &Database,
    provider: &AiProvider,
    job: &AnalysisJob,
) -> Result<AnalysisResult, (String, AnalysisFailure)> {
    let internal = |e: anyhow::Error| {
        error!("Analysis of document {}: {e:#}", job.document_id);
        ("internal error".to_string(), AnalysisFailure::Retry)
    };
    if job.text.trim().is_empty() {
        return Err(("the document has no text".into(), AnalysisFailure::Final));
    }
    if !provider.send_private
        && !privacy::is_local(provider)
        && privacy::looks_private(&job.name, &job.text)
    {
        let message = "not sent: it looks like an identity, health or bank paper, and this \
                       provider is outside the local network";
        return Err((message.into(), AnalysisFailure::Final));
    }
    let mut labels = db.list_labels(job.user_id, true).await.map_err(internal)?;
    labels.sort_by_key(|l| std::cmp::Reverse(l.document_count));
    let offered: Vec<String> = labels
        .iter()
        .take(analysis::MAX_OFFERED_LABELS)
        .map(|l| l.name.clone())
        .collect();
    let (text, truncated) = analysis::excerpt(&job.text, provider.max_input_chars.max(1) as usize);

    let prompt = analysis::prompt(&job.name, &text, &offered);
    let raw = provider::ask(provider, &prompt)
        .await
        .map_err(provider_failure)?;
    let read = analysis::read_answer(&raw).map_err(provider_failure)?;

    let proposals = if provider.extract_facts {
        extract_facts(provider, job, &text, &read.entities).await?
    } else {
        None
    };

    let known: Vec<(Uuid, String)> = labels.into_iter().map(|l| (l.id, l.name)).collect();
    let label_ids = resolve_tags(db, job.user_id, &read.tags, &known, provider.create_labels).await;
    Ok(AnalysisResult {
        suggested_name: read
            .title
            .and_then(|t| naming::document_name(&t, &job.name)),
        summary: read.summary,
        document_type: read.document_type,
        correspondent: read.correspondent,
        document_date: read.document_date,
        language: read.language,
        entities: read.entities,
        proposals,
        label_ids,
        raw,
        model: provider.model.clone(),
        truncated,
        rename: provider.auto_rename,
    })
}

/// What the document says about the names in it. A useless answer costs the proposals, not the
/// analysis.
async fn extract_facts(
    provider: &AiProvider,
    job: &AnalysisJob,
    text: &str,
    entities: &[FoundEntity],
) -> Result<Option<Vec<Proposal>>, (String, AnalysisFailure)> {
    let subjects = extraction::subjects(entities);
    if subjects.is_empty() {
        return Ok(Some(Vec::new()));
    }
    let answer = provider::ask(provider, &extraction::prompt(text, &subjects)).await;
    match answer.and_then(|a| extraction::read_answer(&a, text, &subjects)) {
        Ok(proposals) => Ok(Some(proposals)),
        Err(e @ provider::ProviderError::BadAnswer(_)) => {
            warn!("Document {}: no facts extracted: {e}", job.document_id);
            Ok(None)
        }
        Err(e) => Err(provider_failure(e)),
    }
}

fn provider_failure(e: provider::ProviderError) -> (String, AnalysisFailure) {
    let failure = match &e {
        provider::ProviderError::Unavailable(_) => AnalysisFailure::Wait,
        provider::ProviderError::Rejected(_) => AnalysisFailure::Final,
        provider::ProviderError::BadAnswer(_) => AnalysisFailure::Retry,
    };
    (e.to_string(), failure)
}

/// The labels for `tags`: existing ones whatever their case, new ones when `create` allows.
/// A tag that cannot become a label is dropped; it is a suggestion.
async fn resolve_tags(
    db: &Database,
    user_id: Uuid,
    tags: &[String],
    known: &[(Uuid, String)],
    create: bool,
) -> Vec<Uuid> {
    let mut ids = Vec::new();
    for tag in tags {
        let wanted = tag.to_lowercase();
        if let Some((id, _)) = known.iter().find(|(_, name)| name.to_lowercase() == wanted) {
            ids.push(*id);
            continue;
        }
        let label = CreateLabel {
            name: tag.clone(),
            description: None,
            color: tag_color(tag).to_string(),
            background_color: None,
            icon: None,
        };
        if !create || label.validate().is_err() || db.ensure_label_capacity(user_id).await.is_err()
        {
            continue;
        }
        match db.create_label(user_id, &label).await {
            Ok(label) => ids.push(label.id),
            Err(e) => warn!("Label for a suggested tag not created: {e}"),
        }
    }
    ids
}

fn tag_color(tag: &str) -> &'static str {
    let sum: usize = tag.to_lowercase().bytes().map(usize::from).sum();
    TAG_COLORS[sum % TAG_COLORS.len()]
}
