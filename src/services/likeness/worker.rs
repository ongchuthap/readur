//! Looks at documents in the background to find others like them: new ones, and after an upgrade
//! all there are.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use tracing::{error, info, warn};
use uuid::Uuid;

use crate::db::likeness::{Candidate, DueLikeness, Text};
use crate::db::Database;
use crate::learning::features::{count, Paper, Rarity, Sparse};
use crate::learning::near::{self, Print};
use crate::learning::similar::{Frequencies, Telling};
use crate::learning::words::words;

const IDLE: Duration = Duration::from_secs(5);
/// Documents at a time. What is left after a restart is still marked in the database.
const BATCH: i64 = 20;
/// Never more than this between two batches.
const LONGEST_REST: Duration = Duration::from_secs(30);
/// Documents compared word by word with one that is looked at.
const COMPARED: usize = 12;

pub async fn run(db: Database) {
    match db.mark_outdated_likeness().await {
        Ok(0) => {}
        Ok(count) => info!("{count} documents are compared again in a newer way"),
        Err(e) => error!("Comparing of documents: {e:#}"),
    }
    loop {
        tokio::time::sleep(turn(&db).await).await;
    }
}

/// Looks at one batch and returns how long to rest.
async fn turn(db: &Database) -> Duration {
    let started = Instant::now();
    match look(db).await {
        Ok(0) => IDLE,
        // As long as it worked, so that it takes half a processor at most.
        Ok(_) => started.elapsed().min(LONGEST_REST),
        Err(e) => {
            error!("Comparing of documents: {e:#}");
            IDLE
        }
    }
}

/// Looks at the documents that are due, a batch at most, and returns how many there were.
pub async fn look(db: &Database) -> anyhow::Result<usize> {
    let due = db.claim_due_likeness(BATCH).await?;
    let mut by_user: HashMap<Uuid, Vec<DueLikeness>> = HashMap::new();
    let count = due.len();
    for due in due {
        by_user.entry(due.user_id).or_default().push(due);
    }
    for (user_id, due) in by_user {
        let mut frequencies = db.word_frequencies(user_id).await?;
        let mut rarity = frequencies.rarity();
        let mut counted = Vec::new();
        for due in &due {
            let id = due.document_id;
            match look_at(db, due, &mut frequencies, &mut counted, rarity).await {
                Ok(same) => rarity = same,
                Err(e) => {
                    warn!("Document {id} not compared: {e:#}");
                    rarity = frequencies.rarity();
                }
            }
        }
        if !counted.is_empty() {
            db.save_word_frequencies(user_id, &frequencies, &counted)
                .await?;
        }
    }
    Ok(count)
}

struct Seen {
    counts: Sparse,
    telling: Telling,
    print: Option<Print>,
    rarity: Rarity,
    text: Text,
}

/// Keeps what is telling of a document and finds the ones that may be the same paper. Hands
/// `rarity` back.
async fn look_at(
    db: &Database,
    due: &DueLikeness,
    frequencies: &mut Frequencies,
    counted: &mut Vec<Uuid>,
    rarity: Rarity,
) -> anyhow::Result<Rarity> {
    let (id, user_id) = (due.document_id, due.user_id);
    let texts = db.likeness_texts(user_id, &[id]).await?;
    let Some(text) = texts.into_iter().next() else {
        return Ok(rarity);
    };
    let seen = tokio::task::spawn_blocking(move || see(text, rarity)).await?;
    let found = match &seen.print {
        Some(print) => same_papers(db, user_id, seen.text, print).await?,
        None => Vec::new(),
    };
    db.replace_near_duplicates(user_id, id, &found).await?;
    db.save_likeness(due, &seen.telling, seen.print.as_ref())
        .await?;
    if !due.counted && !seen.counts.is_empty() {
        frequencies.add(&seen.counts);
        counted.push(id);
    }
    Ok(seen.rarity)
}

fn see(text: Text, rarity: Rarity) -> Seen {
    let paper = Paper {
        name: text.name.clone(),
        issuer: text.issuer.clone(),
        kind: text.kind.clone(),
        text: text.text.clone(),
    };
    let counts = match text.text.trim().is_empty() {
        true => Sparse::new(),
        false => count(&paper),
    };
    let readable = text.readable.then(|| words(&text.text, near::MAX_WORDS));
    Seen {
        telling: Telling::of(&counts, &rarity),
        print: readable.and_then(|words| near::print(&words)),
        counts,
        rarity,
        text,
    }
}

/// The likeliest of the documents that share a band, compared word by word.
async fn same_papers(
    db: &Database,
    user_id: Uuid,
    text: Text,
    print: &Print,
) -> anyhow::Result<Vec<(Uuid, f32)>> {
    let candidates = db.near_candidates(user_id, text.id, &print.bands).await?;
    let likeliest = likeliest(print, candidates);
    if likeliest.is_empty() {
        return Ok(Vec::new());
    }
    let others = db.likeness_texts(user_id, &likeliest).await?;
    let compared = tokio::task::spawn_blocking(move || {
        let own = words(&text.text, near::MAX_WORDS);
        let same = |other: &Text| {
            let numbers = [text.number.as_deref(), other.number.as_deref()];
            let theirs = words(&other.text, near::MAX_WORDS);
            Some((other.id, near::same_paper(&own, &theirs, numbers)?))
        };
        others.iter().filter_map(same).collect()
    });
    Ok(compared.await?)
}

/// Papers of one form share their words but not their numbers, so numbers come first.
fn likeliest(print: &Print, candidates: Vec<Candidate>) -> Vec<Uuid> {
    let score = |c: &Candidate| {
        let bands = c.bands.iter().filter(|b| print.bands.contains(b)).count();
        let bands = bands as f32 / print.bands.len().max(1) as f32;
        near::shared(&print.marks, &c.marks) + 0.5 * bands
    };
    let mut ranked: Vec<(f32, Uuid)> = candidates
        .iter()
        .map(|c| (score(c), c.document_id))
        .collect();
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    ranked.truncate(COMPARED);
    ranked.into_iter().map(|(_, id)| id).collect()
}
