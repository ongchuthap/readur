//! Drains the analysis queue with the active provider.

use std::time::{Duration, Instant};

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

/// How long to leave a provider alone that takes no requests: the first time, and at most.
const FIRST_REST: Duration = Duration::from_secs(30);
const LONGEST_REST: Duration = Duration::from_secs(15 * 60);

/// What one look at the queue came to.
#[derive(Debug, PartialEq)]
pub enum Drained {
    /// No provider is active.
    Off,
    /// Nothing is due.
    Idle,
    /// So many documents were tried.
    Tried(usize),
    /// The provider takes no requests, and may have said for how long.
    Unavailable(Option<Duration>),
}

/// The provider that is left alone for a while, and how often in a row it took no request.
#[derive(Default)]
struct Rest {
    provider: Option<(AiProvider, Instant)>,
    refusals: u32,
}

impl Rest {
    /// Another provider, or the same with other settings, is asked at once.
    fn holds(&self, provider: &AiProvider) -> bool {
        self.provider
            .as_ref()
            .is_some_and(|(resting, until)| resting == provider && *until > Instant::now())
    }

    fn begin(&mut self, provider: AiProvider, asked: Option<Duration>) {
        let pause = rest_after(self.refusals, asked);
        self.refusals += 1;
        warn!(
            "{} takes no requests; analysis goes on in {} s",
            provider.name,
            pause.as_secs()
        );
        self.provider = Some((provider, Instant::now() + pause));
    }
}

/// Runs forever, analysing documents as they become due.
pub async fn run(db: Database) {
    let mut rest = Rest::default();
    loop {
        let pause = look(&db, &mut rest).await.unwrap_or_else(|e| {
            error!("Analysis queue: {e:#}");
            OFF
        });
        tokio::time::sleep(pause).await;
    }
}

/// Analyses what is due; returns how long to wait before looking again.
async fn look(db: &Database, rest: &mut Rest) -> anyhow::Result<Duration> {
    let Some(provider) = db.active_ai_provider().await? else {
        return Ok(OFF);
    };
    if rest.holds(&provider) {
        return Ok(IDLE);
    }
    let outcome = drain(db, &provider).await?;
    if let Drained::Unavailable(asked) = outcome {
        rest.begin(provider, asked);
        return Ok(IDLE);
    }
    rest.refusals = 0;
    Ok(match outcome {
        Drained::Tried(_) => Duration::ZERO,
        _ => IDLE,
    })
}

/// How long to wait after `refusals` earlier ones in a row: what the provider asked for, or twice
/// as long each time.
fn rest_after(refusals: u32, asked: Option<Duration>) -> Duration {
    asked
        .unwrap_or_else(|| FIRST_REST * 2u32.pow(refusals.min(10)))
        .clamp(Duration::from_secs(1), LONGEST_REST)
}

/// Analyses one batch of due documents with the active provider.
pub async fn drain_once(db: &Database) -> anyhow::Result<Drained> {
    match db.active_ai_provider().await? {
        Some(provider) => drain(db, &provider).await,
        None => Ok(Drained::Off),
    }
}

async fn drain(db: &Database, provider: &AiProvider) -> anyhow::Result<Drained> {
    let jobs = db
        .claim_analysis_jobs(i64::from(provider.concurrency))
        .await?;
    if jobs.is_empty() {
        return Ok(Drained::Idle);
    }
    let failures =
        futures::future::join_all(jobs.iter().map(|job| process(db, provider, job))).await;
    let refused = failures.into_iter().flatten().find_map(|f| match f {
        AnalysisFailure::Wait(asked) => Some(asked),
        _ => None,
    });
    Ok(refused.map_or(Drained::Tried(jobs.len()), Drained::Unavailable))
}

/// Analyses one document and stores the outcome; returns what went wrong, if anything did.
async fn process(
    db: &Database,
    provider: &AiProvider,
    job: &AnalysisJob,
) -> Option<AnalysisFailure> {
    let (written, failure) = match analyse(db, provider, job).await {
        Ok(result) => (db.complete_analysis(job, &result).await, None),
        Err((message, failure)) => {
            warn!("Analysis of document {} failed: {message}", job.document_id);
            let stored = db.fail_analysis(job, &message, failure).await;
            (stored.map(|()| false), Some(failure))
        }
    };
    match written {
        Ok(true) => info!(
            "Analysed document {} with {}",
            job.document_id, provider.model
        ),
        Ok(false) => {}
        // The claim expires and the job is tried again.
        Err(e) => error!(
            "Outcome of analysing document {} not stored: {e:#}",
            job.document_id
        ),
    }
    failure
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
        document_number: read.document_number,
        signer: read.signer,
        document_date: read.document_date,
        due_date: read.due_date,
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
        provider::ProviderError::Unavailable { retry_after, .. } => {
            AnalysisFailure::Wait(*retry_after)
        }
        provider::ProviderError::Broke(_) => AnalysisFailure::Later,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_provider_is_left_alone_longer_each_time() {
        assert_eq!(rest_after(0, None), FIRST_REST);
        assert_eq!(rest_after(2, None), FIRST_REST * 4);
        assert_eq!(rest_after(1000, None), LONGEST_REST);
        let asked = |s| rest_after(5, Some(Duration::from_secs(s)));
        assert_eq!(asked(7), Duration::from_secs(7));
        assert_eq!(asked(0), Duration::from_secs(1));
        assert_eq!(asked(86_400), LONGEST_REST);
    }
}
