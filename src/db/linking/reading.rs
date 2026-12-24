//! Reads the text of documents for names, right after recognition and in the background.

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::Result;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use super::super::{parties, Database};
use super::decisions::rules_trusted;
use crate::linking::directory::{Directory, KnownName};
use crate::linking::letterhead::{self, Letterhead};
use crate::linking::numbers::NumberKind;
use crate::linking::reader::{self, Reading};
use crate::linking::score::Frequencies;
use crate::linking::stats::Trust;
use crate::linking::text::Text;
use crate::parties::catalogue::PartyKind;

/// Raise it when the rules read more than before: every document is then read once more.
pub const READER_VERSION: i32 = 3;
/// Times a document is tried that cannot be read.
pub const MAX_ATTEMPTS: i32 = 5;
const QUOTE_CHARS: usize = 200;
/// Most automatic links one document gets.
const MAX_AUTO_LINKS: i64 = 8;
/// A document with more names is a list and links to nothing.
const MAX_LINKED_NAMES: i64 = 30;
/// Documents of one name looked at for links; more share it than could be linked for it.
const MAX_SHARING: f64 = 500.0;

/// What one source says about a name in a document.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Seen {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub birth: Option<NaiveDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year: Option<i32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub phones: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub emails: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ward: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub female: Option<bool>,
    /// More than one person of this name is in the paper.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub several: bool,
}

/// Names of one user's records and how common names are, loaded once for many documents.
pub struct Known {
    pub directory: Directory,
    pub frequencies: Frequencies,
    /// How many documents the archive has.
    documents: i64,
}

impl Known {
    pub(in crate::db) async fn load(
        tx: &mut Transaction<'_, Postgres>,
        user_id: Uuid,
    ) -> Result<Self> {
        let names: Vec<(Uuid, String, String)> =
            sqlx::query_as("SELECT party_id, kind, name FROM party_known_names WHERE user_id = $1")
                .bind(user_id)
                .fetch_all(&mut **tx)
                .await?;
        let names = names.into_iter().filter_map(|(party, kind, name)| {
            Some(KnownName {
                party,
                kind: PartyKind::parse(&kind)?,
                name,
            })
        });
        let people: Vec<String> = sqlx::query_scalar(
            "SELECT norm FROM parties WHERE user_id = $1 AND kind = 'person' AND merged_into IS NULL",
        )
        .bind(user_id)
        .fetch_all(&mut **tx)
        .await?;
        Ok(Self {
            directory: Directory::new(names.collect()),
            frequencies: Frequencies::new(people.iter().map(String::as_str)),
            documents: documents(tx, user_id).await?,
        })
    }
}

async fn documents(tx: &mut Transaction<'_, Postgres>, user_id: Uuid) -> Result<i64> {
    let count = "SELECT COUNT(*) FROM document_readings WHERE user_id = $1";
    let count = sqlx::query_scalar(count).bind(user_id);
    Ok(count.fetch_one(&mut **tx).await?)
}

/// Replaces what one source found in a document. `names` are objects with `kind`, `name`, `seen`
/// and optionally `quote`, `text_start` and `text_end`; other sources keep what they found.
pub(in crate::db) async fn replace_source(
    tx: &mut Transaction<'_, Postgres>,
    document_id: Uuid,
    user_id: Uuid,
    source: &str,
    names: Vec<Value>,
) -> Result<()> {
    sqlx::query(
        "UPDATE document_entities SET found = found - $2 WHERE document_id = $1 AND found ? $2",
    )
    .bind(document_id)
    .bind(source)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "INSERT INTO document_entities AS e (document_id, user_id, kind, name, norm, found, quote,
                                             text_start, text_end)
         SELECT DISTINCT ON (n.kind, LOWER(unaccent(n.name)))
                $1, $2, n.kind, n.name, LOWER(unaccent(n.name)),
                jsonb_build_object($3::text, COALESCE(n.seen, '{}')), n.quote, n.text_start, n.text_end
         FROM jsonb_to_recordset($4) AS n(kind TEXT, name TEXT, seen JSONB, quote TEXT,
                                          text_start INT, text_end INT)
         WHERE LOWER(unaccent(n.name)) <> ''
         ON CONFLICT (document_id, kind, norm) DO UPDATE
         SET found = e.found || EXCLUDED.found,
             -- The form with more accents.
             name = CASE WHEN octet_length(EXCLUDED.name) > octet_length(e.name)
                         THEN EXCLUDED.name ELSE e.name END,
             quote = COALESCE(EXCLUDED.quote, e.quote),
             text_start = COALESCE(EXCLUDED.text_start, e.text_start),
             text_end = COALESCE(EXCLUDED.text_end, e.text_end)",
    )
    .bind(document_id)
    .bind(user_id)
    .bind(source)
    .bind(Value::Array(names))
    .execute(&mut **tx)
    .await?;
    sqlx::query("DELETE FROM document_entities WHERE document_id = $1 AND found = '{}'")
        .bind(document_id)
        .execute(&mut **tx)
        .await?;
    sqlx::query(
        "UPDATE document_entities
         SET role = COALESCE(found->'ai'->>'role', found->'rule'->>'role'),
             number = COALESCE(found->'ai'->>'number', found->'rule'->>'number')
         WHERE document_id = $1",
    )
    .bind(document_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Links a document with those it shares a paper number with, or two names that are not in many
/// papers. The rarer what they share, the stronger the link.
pub(in crate::db) async fn relink(
    tx: &mut Transaction<'_, Postgres>,
    document_id: Uuid,
    user_id: Uuid,
    known: Option<&Known>,
) -> Result<()> {
    let archive = match known {
        Some(known) => known.documents,
        None => documents(tx, user_id).await?,
    };
    // Links made from the other end by a later document are kept: they are about this pair too.
    sqlx::query(
        "DELETE FROM document_links WHERE source_id = $1 AND origin = 'auto' AND NOT dismissed",
    )
    .bind(document_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "WITH corpus AS (
             SELECT $6::float8 AS n
         ), mine AS (
             SELECT kind, norm, name, party_id FROM document_entities
             WHERE document_id = $1 AND kind NOT IN ('phone', 'email')
         ), shared AS MATERIALIZED (
             SELECT m.*, CASE WHEN m.party_id IS NULL
                 THEN (SELECT COUNT(*) FROM document_entities e
                       WHERE e.user_id = $2 AND e.kind = m.kind AND e.norm = m.norm)
                 ELSE (SELECT COUNT(DISTINCT e.document_id) FROM document_entities e
                       WHERE e.party_id = m.party_id) END::float8 AS df
             FROM mine m
             WHERE (SELECT COUNT(*) FROM mine WHERE kind IN ('person', 'organization')) <= $4
         ), rare AS (
             SELECT s.*, LN((c.n + 1) / s.df) * CASE WHEN s.kind = 'identifier' THEN 3
                                                     WHEN s.kind = 'topic' THEN 0.5 ELSE 1 END AS weight
             FROM shared s CROSS JOIN corpus c
             WHERE s.df <= CASE WHEN s.kind = 'identifier' THEN GREATEST(50, c.n * 0.1)
                                ELSE GREATEST(5, LEAST(c.n * 0.1, $5)) END
         ), others AS (
             SELECT DISTINCT r.kind, r.name, r.norm, r.df, r.weight, e.document_id
             FROM rare r JOIN document_entities e ON e.party_id = r.party_id
             WHERE r.party_id IS NOT NULL
             UNION ALL
             SELECT r.kind, r.name, r.norm, r.df, r.weight, e.document_id
             FROM rare r JOIN document_entities e
               ON e.user_id = $2 AND e.kind = r.kind AND e.norm = r.norm
             WHERE r.party_id IS NULL
         ), related AS (
             SELECT o.document_id, SUM(o.weight) AS score,
                    string_agg(o.name, ', ' ORDER BY o.df, o.name) AS reason
             FROM others o WHERE o.document_id <> $1
             GROUP BY o.document_id
             HAVING BOOL_OR(o.kind = 'identifier') OR COUNT(*) >= 2
         )
         INSERT INTO document_links (user_id, source_id, target_id, origin, reason, score)
         SELECT $2, $1, document_id, 'auto', LEFT(reason, 500), score
         FROM related
         WHERE (SELECT COUNT(*) FROM document_entities e
                WHERE e.document_id = related.document_id AND e.kind IN ('person', 'organization')) <= $4
         ORDER BY score DESC, document_id LIMIT $3
         ON CONFLICT DO NOTHING",
    )
    .bind(document_id)
    .bind(user_id)
    .bind(MAX_AUTO_LINKS)
    .bind(MAX_LINKED_NAMES)
    .bind(MAX_SHARING)
    .bind(archive as f64)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Stores what the paper says of itself, with its day and its deadline, and that it has been read.
async fn store_letterhead(
    tx: &mut Transaction<'_, Postgres>,
    document_id: Uuid,
    user_id: Uuid,
    head: &Letterhead,
    (day, due): (Option<NaiveDate>, Option<NaiveDate>),
) -> Result<()> {
    let name = |n: &Option<letterhead::Named>| n.as_ref().map(|n| n.name.clone());
    sqlx::query(
        "INSERT INTO document_readings (document_id, user_id, version, paper_number, paper_day,
             paper_kind, paper_issuer, paper_signer, paper_subject, paper_official, paper_due)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
         ON CONFLICT (document_id) DO UPDATE
         SET due = NULL, attempts = 0, version = EXCLUDED.version,
             paper_number = EXCLUDED.paper_number, paper_day = EXCLUDED.paper_day,
             paper_kind = EXCLUDED.paper_kind, paper_issuer = EXCLUDED.paper_issuer,
             paper_signer = EXCLUDED.paper_signer, paper_subject = EXCLUDED.paper_subject,
             paper_official = EXCLUDED.paper_official, paper_due = EXCLUDED.paper_due",
    )
    .bind(document_id)
    .bind(user_id)
    .bind(READER_VERSION)
    .bind(name(&head.number))
    .bind(day)
    .bind(&head.kind)
    .bind(name(&head.issuer))
    .bind(name(&head.signer))
    .bind(&head.subject)
    .bind(head.official)
    .bind(due)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// What the rules found, as [`replace_source`] takes it: names by rule, and names of records.
fn found(text: &str, reading: &Reading) -> (Vec<Value>, Vec<Value>) {
    let units = Text::new(text);
    let quoted = |span: &std::ops::Range<usize>| {
        let (a, b) = units.quote(span.start, span.end, QUOTE_CHARS);
        (
            units.words(a, b),
            units.utf16(span.start),
            units.utf16(span.end),
        )
    };
    let mut by_rule = Vec::new();
    let mut known = Vec::new();
    for name in &reading.names {
        let (quote, text_start, text_end) = quoted(&name.span);
        let d = &name.details;
        let seen = Seen {
            role: name.role.map(String::from),
            number: match name.kind {
                PartyKind::Person => d.personal.clone(),
                PartyKind::Organization => d.tax.clone(),
            },
            birth: d.birth,
            year: d.birth_year,
            phones: d.phones.clone(),
            emails: d.emails.clone(),
            ward: d.ward.clone(),
            female: name.female,
            several: name.several,
        };
        let entry = json!({
            "kind": name.kind.as_str(), "name": name.name, "seen": seen, "quote": quote,
            "text_start": text_start, "text_end": text_end,
        });
        if name.known {
            known.push(entry.clone());
        }
        if name.ruled {
            by_rule.push(entry);
        }
    }
    // The number of the paper itself first: others name it by that.
    if let Some(own) = &reading.head.number {
        let (quote, text_start, text_end) = quoted(&own.span);
        by_rule.push(json!({
            "kind": "identifier", "name": own.name, "quote": quote,
            "text_start": text_start, "text_end": text_end,
        }));
    }
    let own = reading.head.number.as_ref().map(|n| &n.span);
    let others = reading
        .numbers
        .iter()
        .filter(|n| own.is_none_or(|own| n.span.end <= own.start || own.end <= n.span.start));
    for number in others {
        let kind = match number.kind {
            NumberKind::Phone => "phone",
            NumberKind::Email => "email",
            NumberKind::Paper => "identifier",
            // Personal numbers stay with their owner.
            NumberKind::Personal | NumberKind::Tax => continue,
        };
        let (quote, text_start, text_end) = quoted(&number.span);
        let printed = units.words(number.span.start, number.span.end);
        let name = if kind == "identifier" {
            &printed
        } else {
            &number.value
        };
        by_rule.push(json!({
            "kind": kind, "name": name, "quote": quote, "text_start": text_start, "text_end": text_end,
        }));
    }
    (by_rule, known)
}

/// Replaces the relations the rules read in a document. One the user already decided about is
/// not proposed again.
async fn replace_stated(
    tx: &mut Transaction<'_, Postgres>,
    document_id: Uuid,
    user_id: Uuid,
    text: &str,
    reading: &Reading,
    trust: &HashMap<String, Trust>,
) -> Result<()> {
    sqlx::query(
        "DELETE FROM party_facts WHERE document_id = $1 AND status = 'proposed' AND origin = 'rule'",
    )
    .bind(document_id)
    .execute(&mut **tx)
    .await?;
    let units = Text::new(text);
    let name_at = |place: usize| {
        let place = &reading.places[place];
        let same = |n: &&reader::Name| n.kind == place.kind && n.norm == place.norm;
        reading
            .names
            .iter()
            .find(same)
            .map(|n| (n.kind.as_str(), n.name.clone()))
    };
    let stated: Vec<Value> = reading
        .stated
        .iter()
        .filter(|s| trust.get(s.rule) != Some(&Trust::Off))
        .filter_map(|s| {
            let ((kind, name), (_, value)) = (name_at(s.subject)?, name_at(s.object)?);
            Some(json!({
                "kind": kind, "name": name, "field": s.field, "value": value, "note": s.note,
                "rule": s.rule, "quote": units.words(s.quote.start, s.quote.end),
                "quote_start": units.utf16(s.quote.start), "quote_end": units.utf16(s.quote.end),
            }))
        })
        .collect();
    if stated.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO party_facts (user_id, subject_kind, subject_name, subject_norm, field, value, norm,
                                  note, document_id, quote, quote_start, quote_end, origin, status, rule_key)
         SELECT $2, s.kind, s.name, LOWER(unaccent(s.name)), s.field, s.value, LOWER(unaccent(s.value)),
                s.note, $1, s.quote, s.quote_start, s.quote_end, 'rule', 'proposed', s.rule
         FROM jsonb_to_recordset($3) AS s(kind TEXT, name TEXT, field TEXT, value TEXT, note TEXT,
                                          rule TEXT, quote TEXT, quote_start INT, quote_end INT)
         WHERE NOT EXISTS (
             SELECT 1 FROM party_facts k
             WHERE k.user_id = $2 AND k.subject_norm IS NOT NULL
               AND (k.document_id = $1 AND k.status <> 'proposed' OR k.status = 'rejected')
               AND stated_as(k.field, k.subject_norm, k.norm)
                   = stated_as(s.field, LOWER(unaccent(s.name)), LOWER(unaccent(s.value))))",
    )
    .bind(document_id)
    .bind(user_id)
    .bind(Value::Array(stated))
    .execute(&mut **tx)
    .await?;
    Ok(())
}

impl Database {
    /// Whether the user has names read and linked. It is on until switched off.
    pub async fn linking_enabled(&self, user_id: Uuid) -> Result<bool> {
        let mut tx = self.pool.begin().await?;
        enabled(&mut tx, user_id).await
    }

    /// Switches linking on or off for a user. Off takes away what the rules found and nobody
    /// confirmed; on reads every document again.
    pub async fn set_linking_enabled(&self, user_id: Uuid, on: bool) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        parties::lock_records(&mut tx, user_id).await?;
        sqlx::query(
            "INSERT INTO linking_settings (user_id, enabled) VALUES ($1, $2)
             ON CONFLICT (user_id) DO UPDATE SET enabled = EXCLUDED.enabled",
        )
        .bind(user_id)
        .bind(on)
        .execute(&mut *tx)
        .await?;
        if on {
            sqlx::query(
                "UPDATE document_readings SET due = 'read', due_since = NOW(), attempts = 0
                 WHERE user_id = $1",
            )
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        } else {
            for sql in [
                "UPDATE document_entities SET found = found - 'rule' - 'known'
                 WHERE user_id = $1 AND settled_by IS DISTINCT FROM 'decided'",
                "DELETE FROM document_entities WHERE user_id = $1 AND found = '{}'",
                "UPDATE document_entities SET role = found->'ai'->>'role', number = found->'ai'->>'number',
                        bits = NULL, why = NULL, ask = FALSE
                 WHERE user_id = $1 AND settled_by IS DISTINCT FROM 'decided'",
                "DELETE FROM party_facts WHERE user_id = $1 AND origin = 'rule' AND status = 'proposed'",
                "DELETE FROM parties WHERE user_id = $1 AND tentative",
                "UPDATE document_readings SET due = COALESCE(due, 'settle'), due_since = NOW(), attempts = 0
                 WHERE user_id = $1",
            ] {
                sqlx::query(sql).bind(user_id).execute(&mut *tx).await?;
            }
        }
        tx.commit().await?;
        Ok(())
    }

    /// Reads one document's text for names, numbers and relations, and settles who they are.
    pub async fn read_document_names(
        &self,
        document_id: Uuid,
        known: Option<Arc<Known>>,
    ) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        let document: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT user_id, COALESCE(NULLIF(ocr_text, ''), content, '') FROM documents
             WHERE id = $1 AND user_id IS NOT NULL",
        )
        .bind(document_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((user_id, text)) = document else {
            return Ok(());
        };
        parties::lock_records(&mut tx, user_id).await?;
        let known = match known {
            Some(known) => known,
            None => Arc::new(Known::load(&mut tx, user_id).await?),
        };
        if enabled(&mut tx, user_id).await? {
            let directory = known.clone();
            let (reading, text, (by_rule, listed)) = tokio::task::spawn_blocking(move || {
                let reading = reader::read(&text, &directory.directory);
                let found = found(&text, &reading);
                (reading, text, found)
            })
            .await?;
            replace_source(&mut tx, document_id, user_id, "rule", by_rule).await?;
            replace_source(&mut tx, document_id, user_id, "known", listed).await?;
            let trust = rules_trusted(&mut tx, user_id).await?;
            replace_stated(&mut tx, document_id, user_id, &text, &reading, &trust).await?;
            let days = (reading.day, reading.due);
            store_letterhead(&mut tx, document_id, user_id, &reading.head, days).await?;
            parties::settle_document_with(&mut tx, document_id, user_id, &text, Some(&*known))
                .await?;
        } else {
            // What the paper is says nothing of who has to do with whom, so it is read all the same.
            let (head, days, text) = tokio::task::spawn_blocking(move || {
                let (head, day, due) = reader::read_head(&text);
                (head, (day, due), text)
            })
            .await?;
            store_letterhead(&mut tx, document_id, user_id, &head, days).await?;
            parties::settle_document(&mut tx, document_id, user_id, &text).await?;
        }
        relink(&mut tx, document_id, user_id, Some(&*known)).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Takes the newest documents that are due, counting the attempt so that one that brings the
    /// server down is not tried for ever.
    pub async fn claim_due_readings(&self, limit: i64) -> Result<Vec<(Uuid, Uuid, String)>> {
        Ok(sqlx::query_as(
            "UPDATE document_readings r SET attempts = attempts + 1
             FROM (SELECT document_id FROM document_readings
                   WHERE due IS NOT NULL AND attempts < $1
                   ORDER BY due_since DESC LIMIT $2 FOR UPDATE SKIP LOCKED) d
             WHERE r.document_id = d.document_id
             RETURNING r.document_id, r.user_id, r.due",
        )
        .bind(MAX_ATTEMPTS)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Documents still to be read or settled.
    pub async fn readings_due(&self, user_id: Uuid) -> Result<i64> {
        Ok(sqlx::query_scalar(
            "SELECT COUNT(*) FROM document_readings WHERE user_id = $1 AND due IS NOT NULL AND attempts < $2",
        )
        .bind(user_id)
        .bind(MAX_ATTEMPTS)
        .fetch_one(&self.pool)
        .await?)
    }

    pub async fn load_known_names(&self, user_id: Uuid) -> Result<Known> {
        let mut tx = self.pool.begin().await?;
        Known::load(&mut tx, user_id).await
    }

    /// Has documents read again that were read with older rules, or that those failed on.
    pub async fn mark_outdated_readings(&self) -> Result<u64> {
        let marked = sqlx::query(
            "UPDATE document_readings SET due = 'read', due_since = NOW() - INTERVAL '1 day', attempts = 0
             WHERE version < $1 AND (due IS NULL OR attempts >= $2)",
        )
        .bind(READER_VERSION)
        .bind(MAX_ATTEMPTS)
        .execute(&self.pool)
        .await?;
        Ok(marked.rows_affected())
    }

    /// Looks for names that records got or lost since the last time, and has the documents read
    /// again that have them. Returns how many names there were.
    pub async fn sweep_new_names(&self, limit: i64) -> Result<usize> {
        let mut tx = self.pool.begin().await?;
        let new: Vec<(Uuid, String, String)> = sqlx::query_as(
            "INSERT INTO linking_names (user_id, kind, norm)
             SELECT DISTINCT n.user_id, n.kind, n.norm FROM party_known_names n
             WHERE NOT EXISTS (SELECT 1 FROM linking_names l
                               WHERE l.user_id = n.user_id AND l.kind = n.kind AND l.norm = n.norm)
             LIMIT $1 ON CONFLICT DO NOTHING RETURNING user_id, kind, norm",
        )
        .bind(limit)
        .fetch_all(&mut *tx)
        .await?;
        for (user_id, kind, norm) in &new {
            sqlx::query(
                "UPDATE document_readings r SET due = 'read', due_since = NOW(), attempts = 0
                 FROM documents d
                 WHERE d.id = r.document_id AND r.user_id = $1 AND d.user_id = $1
                   AND d.search_words @@ phraseto_tsquery('public.readur_search', $2)
                   AND NOT EXISTS (SELECT 1 FROM document_entities e
                                   WHERE e.document_id = d.id AND e.kind = $3 AND e.norm = $2)",
            )
            .bind(user_id)
            .bind(norm)
            .bind(kind)
            .execute(&mut *tx)
            .await?;
        }
        let gone: Vec<(Uuid, String, String)> = sqlx::query_as(
            "DELETE FROM linking_names l WHERE NOT EXISTS (
                 SELECT 1 FROM party_known_names n
                 WHERE n.user_id = l.user_id AND n.kind = l.kind AND n.norm = l.norm)
             RETURNING user_id, kind, norm",
        )
        .fetch_all(&mut *tx)
        .await?;
        for (user_id, kind, norm) in &gone {
            sqlx::query(
                "UPDATE document_readings SET due = 'read', due_since = NOW(), attempts = 0
                 WHERE document_id IN (SELECT document_id FROM document_entities
                                       WHERE user_id = $1 AND kind = $2 AND norm = $3)",
            )
            .bind(user_id)
            .bind(kind)
            .bind(norm)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(new.len() + gone.len())
    }

    /// Settles a few documents now and leaves the rest to the background.
    pub async fn settle_or_queue(&self, user_id: Uuid, documents: Vec<Uuid>) -> Result<()> {
        /// More would keep the person waiting who confirmed a name.
        const NOW: usize = 50;
        let (now, later) = documents.split_at(documents.len().min(NOW));
        sqlx::query(
            "UPDATE document_readings SET due = COALESCE(due, 'settle'), due_since = NOW(), attempts = 0
             WHERE document_id = ANY($1)",
        )
        .bind(later)
        .execute(&self.pool)
        .await?;
        if now.is_empty() {
            return Ok(());
        }
        let known = self.load_known_names(user_id).await?;
        for document in now {
            self.settle_document_among(*document, Some(&known)).await?;
        }
        Ok(())
    }

    /// Removes tentative records whose documents are gone.
    pub async fn drop_unused_tentative(&self) -> Result<u64> {
        let dropped = sqlx::query(
            "DELETE FROM parties p WHERE p.tentative
               AND NOT EXISTS (SELECT 1 FROM document_entities e WHERE e.party_id = p.id)",
        )
        .execute(&self.pool)
        .await?;
        Ok(dropped.rows_affected())
    }
}

pub(super) async fn enabled(tx: &mut Transaction<'_, Postgres>, user_id: Uuid) -> Result<bool> {
    let set: Option<bool> =
        sqlx::query_scalar("SELECT enabled FROM linking_settings WHERE user_id = $1")
            .bind(user_id)
            .fetch_optional(&mut **tx)
            .await?;
    Ok(set.unwrap_or(true))
}

/// Known names of several users for one batch of documents.
#[derive(Default)]
pub struct Batch(HashMap<Uuid, Arc<Known>>);

impl Batch {
    pub async fn known(&mut self, db: &Database, user_id: Uuid) -> Result<Arc<Known>> {
        if let Some(known) = self.0.get(&user_id) {
            return Ok(known.clone());
        }
        let known = Arc::new(db.load_known_names(user_id).await?);
        self.0.insert(user_id, known.clone());
        Ok(known)
    }
}
