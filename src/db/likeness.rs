//! What is kept of documents to find others like them. Every query is limited to one user.

use std::collections::HashMap;

use anyhow::Result;
use sqlx::FromRow;
use uuid::Uuid;

use super::Database;
use crate::learning::near::Print;
use crate::learning::similar::{Frequencies, Telling};
use crate::models::likeness::{DocumentBrief, NearDuplicate, PairDecision, SimilarDocument};

/// Raise it when words are read, hashed or kept in another way: every document is then looked at
/// once more.
pub const LIKENESS_VERSION: i32 = 1;
/// Times a document is tried that cannot be looked at.
const MAX_ATTEMPTS: i32 = 5;
/// The text looked at. Longer ones are told apart by this much.
const TEXT_CHARS: i32 = 200_000;
/// Documents that share a band looked at for one document.
const MOST_CANDIDATES: i64 = 6_000;
/// Documents that share a word. Each comes with all its words, and somebody is waiting.
const MOST_SHARING: i64 = 2_000;
/// Recognition this unsure of itself is not worth comparing, in percent.
const LEAST_CONFIDENCE: f32 = 50.0;

/// The columns of [`DocumentBrief`], from `documents d` and `document_details s`.
const BRIEF: &str =
    "d.id, d.original_filename AS name, d.mime_type, d.file_size, s.document_type, \
     s.correspondent, s.document_date, d.created_at";

/// A document to look at.
#[derive(Debug, FromRow)]
pub struct DueLikeness {
    pub document_id: Uuid,
    pub user_id: Uuid,
    /// Its words were counted before.
    pub counted: bool,
    pub due_since: chrono::DateTime<chrono::Utc>,
}

/// The text of a document and what tells it from others.
#[derive(Debug, FromRow)]
pub struct Text {
    pub id: Uuid,
    pub name: String,
    pub text: String,
    pub issuer: Option<String>,
    pub kind: Option<String>,
    pub number: Option<String>,
    /// Recognised well enough to be compared word by word.
    pub readable: bool,
}

#[derive(Debug, FromRow)]
pub struct Candidate {
    pub document_id: Uuid,
    pub marks: Vec<i32>,
    pub bands: Vec<i32>,
}

#[derive(FromRow)]
struct TellingRow {
    document_id: Uuid,
    words: Vec<i32>,
    counts: Vec<i16>,
}

impl TellingRow {
    fn telling(self) -> (Uuid, Telling) {
        let Self {
            document_id,
            words,
            counts,
        } = self;
        (document_id, Telling { words, counts })
    }
}

fn ordered(a: Uuid, b: Uuid) -> (Uuid, Uuid) {
    if a < b {
        (a, b)
    } else {
        (b, a)
    }
}

impl Database {
    /// Marks the documents that were looked at in an older way.
    pub async fn mark_outdated_likeness(&self) -> Result<u64> {
        let mut tx = self.pool.begin().await?;
        let older: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM document_likeness WHERE version BETWEEN 1 AND $1 - 1)",
        )
        .bind(LIKENESS_VERSION)
        .fetch_one(&mut *tx)
        .await?;
        let marked = sqlx::query(
            "UPDATE document_likeness SET due_since = NOW() - INTERVAL '1 day', attempts = 0
             WHERE version < $1 AND (due_since IS NULL OR attempts >= $2)",
        )
        .bind(LIKENESS_VERSION)
        .bind(MAX_ATTEMPTS)
        .execute(&mut *tx)
        .await?;
        if older {
            // They are counted anew, as the same word may now have another place.
            for sql in [
                "DELETE FROM word_frequencies",
                "UPDATE document_likeness SET counted = FALSE WHERE counted",
            ] {
                sqlx::query(sql).execute(&mut *tx).await?;
            }
        }
        // Looked at just before the server stopped, and not counted yet.
        sqlx::query(
            "UPDATE document_likeness SET due_since = NOW() - INTERVAL '1 day', attempts = 0
             WHERE NOT counted AND due_since IS NULL AND words <> '{}'",
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(marked.rows_affected())
    }

    /// The newest documents that are due, counting the attempt so that one that brings the server
    /// down is not tried for ever.
    pub async fn claim_due_likeness(&self, limit: i64) -> Result<Vec<DueLikeness>> {
        Ok(sqlx::query_as(
            "UPDATE document_likeness l SET attempts = attempts + 1, tried_at = NOW()
             FROM (SELECT document_id FROM document_likeness
                   WHERE due_since IS NOT NULL AND attempts < $1
                     -- Longer after each failure.
                     AND (attempts = 0 OR tried_at < NOW() - attempts * INTERVAL '2 minutes')
                   ORDER BY due_since DESC LIMIT $2 FOR UPDATE SKIP LOCKED) d
             WHERE l.document_id = d.document_id
             RETURNING l.document_id, l.user_id, l.counted, l.due_since",
        )
        .bind(MAX_ATTEMPTS)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn likeness_due(&self, user_id: Uuid) -> Result<i64> {
        Ok(sqlx::query_scalar(
            "SELECT COUNT(*) FROM document_likeness
             WHERE user_id = $1 AND due_since IS NOT NULL AND attempts < $2",
        )
        .bind(user_id)
        .bind(MAX_ATTEMPTS)
        .fetch_one(&self.pool)
        .await?)
    }

    pub async fn likeness_texts(&self, user_id: Uuid, ids: &[Uuid]) -> Result<Vec<Text>> {
        Ok(sqlx::query_as(
            "SELECT d.id, d.original_filename AS name,
                    LEFT(COALESCE(NULLIF(d.ocr_text, ''), d.content, ''), $3) AS text,
                    s.correspondent AS issuer, s.document_type AS kind,
                    s.document_number AS number,
                    COALESCE(d.ocr_confidence, 100) >= $4 AS readable
             FROM documents d JOIN document_details s ON s.document_id = d.id
             WHERE d.user_id = $1 AND d.id = ANY($2)",
        )
        .bind(user_id)
        .bind(ids)
        .bind(TEXT_CHARS)
        .bind(LEAST_CONFIDENCE)
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn word_frequencies(&self, user_id: Uuid) -> Result<Frequencies> {
        let kept: Option<(i32, Vec<u8>)> = sqlx::query_as(
            "SELECT documents, having_word FROM word_frequencies WHERE user_id = $1",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(kept
            .and_then(|(documents, bytes)| Frequencies::from_bytes(documents as u32, &bytes))
            .unwrap_or_default())
    }

    /// Stores the counts with the words of `counted` added.
    pub async fn save_word_frequencies(
        &self,
        user_id: Uuid,
        words: &Frequencies,
        counted: &[Uuid],
    ) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO word_frequencies (user_id, documents, having_word) VALUES ($1, $2, $3)
             ON CONFLICT (user_id) DO UPDATE
             SET documents = EXCLUDED.documents, having_word = EXCLUDED.having_word",
        )
        .bind(user_id)
        .bind(words.documents as i32)
        .bind(words.to_bytes())
        .execute(&mut *tx)
        .await?;
        sqlx::query("UPDATE document_likeness SET counted = TRUE WHERE document_id = ANY($1)")
            .bind(counted)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Keeps what was found out about a document, which is then done with unless it changed
    /// meanwhile.
    pub async fn save_likeness(
        &self,
        due: &DueLikeness,
        telling: &Telling,
        print: Option<&Print>,
    ) -> Result<()> {
        let none: &[i32] = &[];
        sqlx::query(
            "UPDATE document_likeness SET words = $2, counts = $3, bands = $4, marks = $5,
                 version = $6, due_since = CASE WHEN due_since > $7 THEN due_since END,
                 attempts = 0
             WHERE document_id = $1",
        )
        .bind(due.document_id)
        .bind(&telling.words)
        .bind(&telling.counts)
        .bind(print.map_or(none, |p| &p.bands))
        .bind(print.map_or(none, |p| &p.marks))
        .bind(LIKENESS_VERSION)
        .bind(due.due_since)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Other documents of the user that nearly the same text may be in.
    pub async fn near_candidates(
        &self,
        user_id: Uuid,
        document_id: Uuid,
        bands: &[i32],
    ) -> Result<Vec<Candidate>> {
        Ok(sqlx::query_as(
            "SELECT document_id, marks, bands FROM document_likeness
             WHERE user_id = $1 AND document_id <> $2 AND bands && $3 LIMIT $4",
        )
        .bind(user_id)
        .bind(document_id)
        .bind(bands)
        .bind(MOST_CANDIDATES)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Replaces the open pairs of a document. What the user decided on stays.
    pub async fn replace_near_duplicates(
        &self,
        user_id: Uuid,
        document_id: Uuid,
        found: &[(Uuid, f32)],
    ) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        // Documents before pairs, as deleting a document does it, or the two could wait for each
        // other.
        let mut ids: Vec<Uuid> = found.iter().map(|(id, _)| *id).collect();
        ids.push(document_id);
        sqlx::query("SELECT 1 FROM documents WHERE id = ANY($1) ORDER BY id FOR KEY SHARE")
            .bind(&ids)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "DELETE FROM near_duplicates
             WHERE (first_id = $1 OR second_id = $1) AND user_id = $2 AND decision IS NULL",
        )
        .bind(document_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
        for (other, likeness) in found {
            let (first, second) = ordered(document_id, *other);
            // One of them may have been deleted meanwhile.
            sqlx::query(
                "INSERT INTO near_duplicates (first_id, second_id, user_id, likeness)
                 SELECT a.id, b.id, $3, $4 FROM documents a, documents b
                 WHERE a.id = $1 AND b.id = $2 AND a.user_id = $3 AND b.user_id = $3
                 ON CONFLICT DO NOTHING",
            )
            .bind(first)
            .bind(second)
            .bind(user_id)
            .bind(likeness)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// What is kept of one document; `None` until it was looked at, and while it has to be again.
    pub async fn telling_words(&self, user_id: Uuid, document_id: Uuid) -> Result<Option<Telling>> {
        let row: Option<TellingRow> = sqlx::query_as(
            "SELECT document_id, words, counts FROM document_likeness
             WHERE user_id = $1 AND document_id = $2 AND version > 0 AND due_since IS NULL",
        )
        .bind(user_id)
        .bind(document_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|row| row.telling().1))
    }

    /// Documents with one of `words`, but not those linked with `document_id`, nor those that
    /// may be the same paper, which are listed on their own.
    pub async fn documents_with_words(
        &self,
        user_id: Uuid,
        document_id: Uuid,
        words: &[i32],
    ) -> Result<Vec<(Uuid, Telling)>> {
        let rows: Vec<TellingRow> = sqlx::query_as(
            "SELECT l.document_id, l.words, l.counts FROM document_likeness l
             WHERE l.user_id = $1 AND l.document_id <> $2 AND l.words && $3
               AND l.document_id NOT IN (
                   SELECT CASE WHEN source_id = $2 THEN target_id ELSE source_id END
                   FROM document_links
                   WHERE (source_id = $2 OR target_id = $2) AND origin = 'user' AND NOT dismissed
                   UNION ALL
                   SELECT CASE WHEN first_id = $2 THEN second_id ELSE first_id END
                   FROM near_duplicates
                   WHERE (first_id = $2 OR second_id = $2) AND decision IS NULL)
             LIMIT $4",
        )
        .bind(user_id)
        .bind(document_id)
        .bind(words)
        .bind(MOST_SHARING)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(TellingRow::telling).collect())
    }

    pub async fn document_briefs(
        &self,
        user_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, DocumentBrief>> {
        let sql = format!(
            "SELECT {BRIEF} FROM documents d JOIN document_details s ON s.document_id = d.id
             WHERE d.user_id = $1 AND d.id = ANY($2)"
        );
        let briefs: Vec<DocumentBrief> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(user_id)
            .bind(ids)
            .fetch_all(&self.pool)
            .await?;
        Ok(briefs.into_iter().map(|b| (b.id, b)).collect())
    }

    /// The documents that may be the same paper as this one, not decided on, the likeliest first.
    pub async fn same_papers(
        &self,
        user_id: Uuid,
        document_id: Uuid,
    ) -> Result<Vec<SimilarDocument>> {
        let pairs: Vec<(Uuid, f32)> = sqlx::query_as(
            "SELECT CASE WHEN first_id = $2 THEN second_id ELSE first_id END, likeness
             FROM near_duplicates
             WHERE user_id = $1 AND (first_id = $2 OR second_id = $2) AND decision IS NULL
             ORDER BY likeness DESC, 1",
        )
        .bind(user_id)
        .bind(document_id)
        .fetch_all(&self.pool)
        .await?;
        self.briefed(user_id, pairs).await
    }

    /// The documents of a ranked list with what is shown of each.
    pub async fn briefed(
        &self,
        user_id: Uuid,
        ranked: Vec<(Uuid, f32)>,
    ) -> Result<Vec<SimilarDocument>> {
        let ids: Vec<Uuid> = ranked.iter().map(|(id, _)| *id).collect();
        let mut briefs = self.document_briefs(user_id, &ids).await?;
        let with_brief = |(id, likeness)| {
            let document = briefs.remove(&id)?;
            Some(SimilarDocument { document, likeness })
        };
        Ok(ranked.into_iter().filter_map(with_brief).collect())
    }

    /// Pairs that may be one paper and nobody decided on, the likeliest first, and how many there
    /// are.
    pub async fn near_duplicates(
        &self,
        user_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<NearDuplicate>, i64)> {
        let total = sqlx::query_scalar(
            "SELECT COUNT(*) FROM near_duplicates WHERE user_id = $1 AND decision IS NULL",
        )
        .bind(user_id)
        .fetch_one(&self.pool)
        .await?;
        let pairs: Vec<(Uuid, Uuid, f32)> = sqlx::query_as(
            "SELECT first_id, second_id, likeness FROM near_duplicates
             WHERE user_id = $1 AND decision IS NULL
             ORDER BY likeness DESC, first_id, second_id LIMIT $2 OFFSET $3",
        )
        .bind(user_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await?;
        let ids: Vec<Uuid> = pairs.iter().flat_map(|(a, b, _)| [*a, *b]).collect();
        let briefs = self.document_briefs(user_id, &ids).await?;
        let pair = |(a, b, likeness)| {
            let (a, b) = (briefs.get(&a)?.clone(), briefs.get(&b)?.clone());
            let (first, second) = if a.created_at <= b.created_at {
                (a, b)
            } else {
                (b, a)
            };
            Some(NearDuplicate {
                first,
                second,
                likeness,
            })
        };
        Ok((pairs.into_iter().filter_map(pair).collect(), total))
    }

    /// Remembers what the user said of a pair. False when there is no such pair of theirs.
    pub async fn decide_near_duplicate(
        &self,
        user_id: Uuid,
        a: Uuid,
        b: Uuid,
        decision: PairDecision,
    ) -> Result<bool> {
        let (first, second) = ordered(a, b);
        let decided = sqlx::query(
            "UPDATE near_duplicates SET decision = $4, decided_at = NOW()
             WHERE first_id = $1 AND second_id = $2 AND user_id = $3",
        )
        .bind(first)
        .bind(second)
        .bind(user_id)
        .bind(decision.as_str())
        .execute(&self.pool)
        .await?;
        Ok(decided.rows_affected() > 0)
    }
}
