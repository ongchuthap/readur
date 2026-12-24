//! Which records a document concerns: links made from the names and numbers in it, links made by
//! hand, and the names still waiting for a decision.

use std::collections::HashMap;

use anyhow::Result;
use sqlx::{FromRow, Postgres, Transaction};
use uuid::Uuid;

use super::super::linking::{self, Known};
use super::super::Database;
use super::accounts::evidence;
use super::facts;
use super::{fields_of, insert_party, kind, lock_records, PartyRow, MEMBERS};
use crate::models::parties::{DocumentParty, FactDocument, Mention, PartyRef};
use crate::parties::catalogue::{catalogue, FieldShape, PartyKind};
use crate::parties::evidence::{self as mentions, Held, Says};
use crate::parties::facts::{NewFact, Origin};
use crate::parties::matching::{self, Evidence, Verdict, Why};

/// Records offered for a name that belongs to none.
const MAX_CANDIDATES: usize = 4;
/// Documents a name is in before it is asked about for that alone: this many, and in a large
/// archive one of so many, as nobody answers thousands of questions.
const MIN_DOCUMENTS: i64 = 3;
const ONE_DOCUMENT_OF: i64 = 200;
/// How alike two names are before one is offered for the other.
const SIMILAR: f32 = 0.45;

#[derive(Debug, FromRow)]
struct Named {
    kind: String,
    name: String,
    norm: String,
    role: Option<String>,
    number: Option<String>,
    ruled: bool,
    rule_party: Option<Uuid>,
    named: Vec<Uuid>,
    /// Analysis found it, not only the rules.
    analyzed: bool,
}

/// A link to make.
#[derive(Default)]
struct Found {
    roles: Vec<String>,
    printed: Option<String>,
    reason: String,
}

/// Settles every name and number of a document: replaces its automatic links, and gives each
/// name its record. Links made or removed by hand stay as they are.
pub(in crate::db) async fn settle_document(
    tx: &mut Transaction<'_, Postgres>,
    document_id: Uuid,
    user_id: Uuid,
    text: &str,
) -> Result<()> {
    settle_document_with(tx, document_id, user_id, text, None).await
}

/// [`settle_document`] with the names of the user's records loaded before.
pub(in crate::db) async fn settle_document_with(
    tx: &mut Transaction<'_, Postgres>,
    document_id: Uuid,
    user_id: Uuid,
    text: &str,
    known_names: Option<&Known>,
) -> Result<()> {
    lock_records(tx, user_id).await?;
    sqlx::query(
        "DELETE FROM document_parties WHERE document_id = $1 AND origin = 'auto' AND NOT dismissed",
    )
    .bind(document_id)
    .execute(&mut **tx)
    .await?;

    let names: Vec<Named> = sqlx::query_as(
        "SELECT e.kind, e.name, e.norm, e.role, e.number, r.norm IS NOT NULL AS ruled,
                COALESCE(p.merged_into, p.id) AS rule_party, e.found ? 'ai' AS analyzed,
                ARRAY(SELECT DISTINCT n.party_id FROM party_known_names n
                      WHERE n.user_id = $2 AND n.kind = e.kind AND n.norm = e.norm) AS named
         FROM document_entities e
         LEFT JOIN party_name_rules r ON r.user_id = $2 AND r.kind = e.kind AND r.norm = e.norm
         LEFT JOIN parties p ON p.id = r.party_id
         WHERE e.document_id = $1 AND e.kind IN ('person', 'organization')
         ORDER BY e.kind, e.norm",
    )
    .bind(document_id)
    .bind(user_id)
    .fetch_all(&mut **tx)
    .await?;

    let mut mentioned = mentions::Found::in_text(text);
    let printed_number = |n: &Named| n.number.as_deref().map(alphanumeric);
    for number in names.iter().filter_map(printed_number) {
        mentioned.insert(number);
    }
    let evidence = evidence(tx, user_id, document_id, text, &mentioned).await?;
    let decided: Vec<(Uuid, bool)> = sqlx::query_as(
        "SELECT COALESCE(p.merged_into, p.id), BOOL_AND(l.dismissed)
         FROM document_parties l JOIN parties p ON p.id = l.party_id
         WHERE l.document_id = $1 GROUP BY 1",
    )
    .bind(document_id)
    .fetch_all(&mut **tx)
    .await?;
    let of = |dismissed| -> Vec<Uuid> {
        let kept = decided.iter().filter(|(_, d)| *d == dismissed);
        kept.map(|(party, _)| *party).collect()
    };
    let (by_hand, removed) = (of(false), of(true));
    let known: Vec<Uuid> = names
        .iter()
        .flat_map(|n| n.named.iter().copied().chain(n.rule_party))
        .collect();
    let official_numbers = official_numbers(tx, &known).await?;

    let mut found: HashMap<Uuid, Found> = HashMap::new();
    for (held, says) in &evidence {
        if *says == Says::Surely {
            found.entry(held.party).or_default().reason = held.reason();
        }
    }
    for (party, value) in linking::contacts_held(tx, user_id, document_id).await? {
        let link = found.entry(party).or_default();
        if link.reason.is_empty() {
            link.reason = value;
        }
    }
    let mut present = by_hand.clone();
    present.extend(found.keys());

    let verdicts: Vec<Verdict> = names
        .iter()
        .map(|name| {
            let number = printed_number(name);
            let mut here = name.named.iter().filter(|p| by_hand.contains(p));
            if let (Some(party), None) = (here.next(), here.next()) {
                return Verdict::Link(*party, Why::Decided);
            }
            let evidence = Evidence {
                numbered: number.as_ref().map_or_else(Vec::new, |number| {
                    let holds = |held: &Held, says: &Says| {
                        held.norm == *number && (held.is_identity_number() || *says == Says::Surely)
                    };
                    let mut ids: Vec<Uuid> = evidence
                        .iter()
                        .filter(|(held, says)| holds(held, says))
                        .map(|(held, _)| held.party)
                        .collect();
                    ids.sort_unstable();
                    ids.dedup();
                    ids
                }),
                number,
                rule: name.ruled.then_some(name.rule_party),
                named: name.named.clone(),
                present: present.clone(),
                official_numbers: official_numbers.clone(),
            };
            match matching::settle(kind(&name.kind), &evidence) {
                Verdict::Link(party, _) if removed.contains(&party) => Verdict::Ask,
                verdict => verdict,
            }
        })
        .collect();
    let paper = linking::Paper {
        id: document_id,
        user_id,
        by_hand: &by_hand,
        removed: &removed,
    };
    let settled = settle_names(tx, &paper, &names, &verdicts, present, known_names).await?;

    for (name, (party, why)) in names.iter().zip(settled) {
        attach_proposals(tx, user_id, document_id, name, party).await?;
        let Some(party) = party else { continue };
        let link = found.entry(party).or_default();
        link.printed.get_or_insert_with(|| name.name.clone());
        if let Some(role) = name.role.as_ref().filter(|r| !link.roles.contains(r)) {
            link.roles.push(role.clone());
        }
        if link.reason.is_empty() {
            link.reason = match (why, &name.number) {
                (Why::Number, Some(number)) => number.clone(),
                _ => name.name.clone(),
            };
        }
    }

    for (party, link) in found {
        // Not where the user linked or removed this record, or one merged with it.
        sqlx::query(
            "INSERT INTO document_parties (document_id, party_id, user_id, roles, printed_name, origin, reason)
             SELECT $1, $2, $3, $4, $5, 'auto', LEFT($6, 500)
             WHERE NOT EXISTS (
                 SELECT 1 FROM document_parties l JOIN parties m ON m.id = l.party_id
                 WHERE l.document_id = $1 AND (m.id = $2 OR m.merged_into = $2))",
        )
        .bind(document_id)
        .bind(party)
        .bind(user_id)
        .bind(link.roles)
        .bind(link.printed)
        .bind(link.reason)
        .execute(&mut **tx)
        .await?;
    }
    linking::drop_repeated(tx, user_id, document_id).await
}

/// Gives each name the record its verdict says, weighs those left open, and keeps the outcome
/// with the names. Returns the record of each name and what said so. `present` are the records
/// the document is about whatever its names are.
async fn settle_names(
    tx: &mut Transaction<'_, Postgres>,
    paper: &linking::Paper<'_>,
    names: &[Named],
    verdicts: &[Verdict],
    present: Vec<Uuid>,
    known_names: Option<&Known>,
) -> Result<Vec<(Option<Uuid>, Why)>> {
    let by_name = |(name, verdict): (&Named, &Verdict)| match verdict {
        Verdict::Link(party, Why::Decided | Why::Name) if !paper.by_hand.contains(party) => {
            Some((name.kind.clone(), name.norm.clone(), *party))
        }
        _ => None,
    };
    let given: Vec<(String, String, Uuid)> =
        names.iter().zip(verdicts).filter_map(by_name).collect();
    let namesakes = linking::contradicted(tx, paper.id, &given).await?;
    let mut settled: Vec<(Option<Uuid>, Why)> = Vec::with_capacity(names.len());
    let mut open: Vec<(&str, &str)> = Vec::new();
    for (name, verdict) in names.iter().zip(verdicts) {
        settled.push(match *verdict {
            Verdict::Link(party, why) if why == Why::Number || !namesakes.contains(&name.norm) => {
                (Some(party), why)
            }
            Verdict::Create if name.analyzed => {
                let code = name.number.as_deref().map(alphanumeric).unwrap_or_default();
                let party = create_organization(tx, paper.user_id, paper.id, &name.name, code);
                (Some(party.await?), Why::Number)
            }
            Verdict::Leave => (None, Why::Decided),
            _ => {
                open.push((&name.kind, &name.norm));
                (None, Why::Name)
            }
        });
    }
    let mut taken = present;
    taken.extend(settled.iter().filter_map(|(party, _)| *party));
    let likely = linking::likely_records(tx, paper, &open, &taken, known_names).await?;
    for (name, settled) in names.iter().zip(&mut settled) {
        if let Some(party) = likely.get(&(name.kind.clone(), name.norm.clone())) {
            *settled = (Some(*party), Why::Likely);
        }
    }
    let kept = names
        .iter()
        .zip(&settled)
        .map(|(name, (party, why))| linking::Kept {
            kind: &name.kind,
            norm: &name.norm,
            party: *party,
            by: why.as_str(),
        });
    linking::keep_records(tx, paper, kept.collect()).await?;
    Ok(settled)
}

async fn official_numbers(
    tx: &mut Transaction<'_, Postgres>,
    parties: &[Uuid],
) -> Result<Vec<(Uuid, String)>> {
    Ok(sqlx::query_as(
        "SELECT COALESCE(p.merged_into, p.id), f.norm FROM party_facts f JOIN parties p ON p.id = f.party_id
         WHERE COALESCE(p.merged_into, p.id) = ANY($1) AND f.status = 'accepted'
           AND f.field IN ('id.national', 'id.tax')",
    )
    .bind(parties)
    .fetch_all(&mut **tx)
    .await?)
}

async fn create_organization(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    document_id: Uuid,
    name: &str,
    tax_code: String,
) -> Result<Uuid> {
    let id = insert_party(tx, user_id, PartyKind::Organization, name).await?;
    let fact = NewFact {
        norm: Some(tax_code.clone()),
        document_id: Some(document_id),
        origin: Origin::Ai,
        ..NewFact::text("id.tax", &tax_code)
    };
    facts::insert(tx, user_id, id, &fact).await?;
    Ok(id)
}

/// Moves what this document says about a name to the record the name now has, leaving out what
/// the record already says or once rejected. Without a record it stays with the name.
async fn attach_proposals(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    document_id: Uuid,
    name: &Named,
    party: Option<Uuid>,
) -> Result<()> {
    sqlx::query(
        "UPDATE party_facts SET party_id = $1
         WHERE document_id = $2 AND status = 'proposed' AND party_id IS DISTINCT FROM $1
           AND subject_kind = $3 AND subject_norm = $4",
    )
    .bind(party)
    .bind(document_id)
    .bind(&name.kind)
    .bind(&name.norm)
    .execute(&mut **tx)
    .await?;
    let Some(party) = party else { return Ok(()) };
    let sql = format!(
        "DELETE FROM party_facts f WHERE f.document_id = $2 AND f.status = 'proposed'
           AND f.party_id IN {MEMBERS}
           AND EXISTS (SELECT 1 FROM party_facts k
                       WHERE k.party_id IN {MEMBERS} AND k.id <> f.id AND k.field = f.field
                         AND (k.status <> 'proposed' OR k.created_at < f.created_at)
                         AND (f.service IS NULL OR k.service = f.service)
                         AND ((k.norm = f.norm AND (k.norm <> '' OR k.start_min IS NOT DISTINCT FROM f.start_min
                                      OR (k.start_min >= f.start_min AND k.start_max <= f.start_max)))
                              OR (f.norm <> '' AND k.related_party_id IN (
                                      SELECT n.party_id FROM party_known_names n
                                      WHERE n.user_id = $3 AND n.norm = f.norm))))"
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(party)
        .bind(document_id)
        .bind(user_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Points accepted relations that only have the other party's name to its record, when exactly
/// one record goes by it.
async fn resolve_relations(tx: &mut Transaction<'_, Postgres>, user_id: Uuid) -> Result<()> {
    sqlx::query(
        "UPDATE party_facts f SET related_party_id = found.party_id, updated_at = NOW()
         FROM (SELECT f.id, MIN(n.party_id::text)::uuid AS party_id
               FROM party_facts f JOIN party_known_names n ON n.user_id = f.user_id AND n.norm = f.norm
               WHERE f.user_id = $1 AND f.status = 'accepted' AND f.related_party_id IS NULL
                 AND f.field = ANY($2) AND f.norm <> '' AND n.party_id <> f.party_id
               GROUP BY f.id HAVING COUNT(DISTINCT n.party_id) = 1) found
         WHERE f.id = found.id",
    )
    .bind(user_id)
    .bind(fields_of(FieldShape::Relation))
    .execute(&mut **tx)
    .await?;
    Ok(())
}

fn alphanumeric(value: &str) -> String {
    value
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_uppercase)
        .collect()
}

impl Database {
    /// Settles the names and numbers of one document again.
    pub async fn settle_document_parties(&self, document_id: Uuid) -> Result<()> {
        self.settle_document_among(document_id, None).await
    }

    /// The same with the names of the user's records loaded before.
    pub async fn settle_document_among(
        &self,
        document_id: Uuid,
        known: Option<&Known>,
    ) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        let document: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT user_id, COALESCE(NULLIF(ocr_text, ''), content, '') FROM documents
             WHERE id = $1 AND user_id IS NOT NULL",
        )
        .bind(document_id)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some((user_id, text)) = document {
            settle_document_with(&mut tx, document_id, user_id, &text, known).await?;
            sqlx::query(
                "UPDATE document_readings SET due = NULL, attempts = 0
                 WHERE document_id = $1 AND due = 'settle'",
            )
            .bind(document_id)
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
        }
        Ok(())
    }

    /// Settles again every document that prints a name or number of this record, after the record
    /// was made or changed.
    pub async fn settle_documents_of_party(&self, user_id: Uuid, party_id: Uuid) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        resolve_relations(&mut tx, user_id).await?;
        tx.commit().await?;

        let patterns = self.printed_numbers(party_id).await?;
        let documents: Vec<Uuid> = sqlx::query_scalar(
            "SELECT e.document_id FROM document_entities e
             JOIN party_known_names n ON n.user_id = e.user_id AND n.kind = e.kind AND n.norm = e.norm
             WHERE e.user_id = $1 AND n.party_id = $2
             UNION
             SELECT e.document_id FROM document_entities e
             JOIN party_facts f ON f.user_id = e.user_id AND f.field = e.kind AND f.norm = e.norm
             JOIN parties m ON m.id = f.party_id
             WHERE e.user_id = $1 AND e.kind IN ('phone', 'email') AND (m.id = $2 OR m.merged_into = $2)
             UNION
             SELECT d.id FROM documents d
             WHERE d.user_id = $1 AND $4 AND COALESCE(NULLIF(d.ocr_text, ''), d.content, '') ~* ANY($3)",
        )
        .bind(user_id)
        .bind(party_id)
        .bind(&patterns)
        .bind(!patterns.is_empty())
        .fetch_all(&self.pool)
        .await?;
        self.settle_or_queue(user_id, documents).await
    }

    /// Links accepted relations of the user's to the records they name.
    pub async fn resolve_party_relations(&self, user_id: Uuid) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        resolve_relations(&mut tx, user_id).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Remembers what a name found in documents stands for (`None`: nothing worth asking about)
    /// and settles the documents that print it.
    pub async fn settle_name(
        &self,
        user_id: Uuid,
        name_kind: PartyKind,
        name: &str,
        party_id: Option<Uuid>,
    ) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        lock_records(&mut tx, user_id).await?;
        let documents: Vec<Uuid> = sqlx::query_scalar(
            "SELECT document_id FROM document_entities
             WHERE user_id = $1 AND kind = $2 AND norm = LOWER(unaccent($3))",
        )
        .bind(user_id)
        .bind(name_kind.as_str())
        .bind(name)
        .fetch_all(&mut *tx)
        .await?;
        if !linking::join_tentative(&mut tx, user_id, name_kind, name, party_id).await? {
            sqlx::query(
                "INSERT INTO party_name_rules (user_id, kind, norm, party_id)
                 VALUES ($1, $2, LOWER(unaccent($3)), $4)
                 ON CONFLICT (user_id, kind, norm) DO UPDATE SET party_id = EXCLUDED.party_id",
            )
            .bind(user_id)
            .bind(name_kind.as_str())
            .bind(name)
            .bind(party_id)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        self.settle_or_queue(user_id, documents).await
    }

    /// Links one of the user's documents to one of their records, or changes the roles of the
    /// link (`None` leaves them). False when either is not theirs.
    pub async fn link_document_party(
        &self,
        user_id: Uuid,
        document_id: Uuid,
        party_id: Uuid,
        roles: Option<&[String]>,
    ) -> Result<bool> {
        let mut tx = self.pool.begin().await?;
        // Links of merged records to the same document become this one.
        let earlier: Vec<Vec<String>> = sqlx::query_scalar(
            "DELETE FROM document_parties l USING parties m
             WHERE m.id = l.party_id AND m.merged_into = $1 AND l.document_id = $2 AND l.user_id = $3
             RETURNING l.roles",
        )
        .bind(party_id)
        .bind(document_id)
        .bind(user_id)
        .fetch_all(&mut *tx)
        .await?;
        let initial = roles.map_or_else(|| earlier.concat(), <[String]>::to_vec);
        let linked = sqlx::query(
            "INSERT INTO document_parties AS l (document_id, party_id, user_id, roles, origin)
             SELECT d.id, p.id, $1, $4, 'user' FROM documents d, parties p
             WHERE d.id = $2 AND p.id = $3 AND d.user_id = $1 AND p.user_id = $1
             ON CONFLICT (document_id, party_id) DO UPDATE
             SET origin = 'user', dismissed = FALSE,
                 roles = CASE WHEN $5 THEN EXCLUDED.roles ELSE l.roles END",
        )
        .bind(user_id)
        .bind(document_id)
        .bind(party_id)
        .bind(initial)
        .bind(roles.is_some())
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(linked.rows_affected() > 0)
    }

    /// Removes a link for good: it is remembered so analysis does not make it again.
    pub async fn unlink_document_party(
        &self,
        user_id: Uuid,
        document_id: Uuid,
        party_id: Uuid,
    ) -> Result<bool> {
        let sql = format!(
            "UPDATE document_parties SET dismissed = TRUE, origin = 'auto'
             WHERE document_id = $2 AND user_id = $3 AND NOT dismissed AND party_id IN {MEMBERS}"
        );
        let removed = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(party_id)
            .bind(document_id)
            .bind(user_id)
            .execute(&self.pool)
            .await?;
        Ok(removed.rows_affected() > 0)
    }

    /// The records one of the user's documents concerns, issuer first.
    pub async fn document_parties(
        &self,
        user_id: Uuid,
        document_id: Uuid,
    ) -> Result<Vec<DocumentParty>> {
        #[derive(FromRow)]
        struct Row {
            id: Uuid,
            kind: String,
            name: String,
            roles: Vec<String>,
            printed_name: Option<String>,
            origin: String,
            reason: Option<String>,
        }
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT DISTINCT ON (p.id) p.id, p.kind, p.name, l.roles,
                    CASE WHEN LOWER(unaccent(l.printed_name)) <> p.norm THEN l.printed_name END AS printed_name,
                    l.origin, l.reason
             FROM document_parties l JOIN parties own ON own.id = l.party_id
             JOIN parties p ON p.id = COALESCE(own.merged_into, own.id)
             WHERE l.document_id = $1 AND l.user_id = $2 AND NOT l.dismissed
             ORDER BY p.id, l.origin DESC, cardinality(l.roles) DESC",
        )
        .bind(document_id)
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;
        let mut parties: Vec<DocumentParty> = rows
            .into_iter()
            .map(|r| DocumentParty {
                party: PartyRef {
                    id: r.id,
                    kind: kind(&r.kind),
                    name: r.name,
                },
                roles: r.roles,
                printed_name: r.printed_name,
                origin: r.origin,
                reason: r.reason,
            })
            .collect();
        let rank = |p: &DocumentParty| {
            let roles = catalogue().roles.iter();
            let place = |role: &String| roles.clone().position(|r| r.key == *role);
            p.roles.iter().filter_map(place).min().unwrap_or(usize::MAX)
        };
        parties.sort_by_key(|p| (rank(p), p.party.name.to_lowercase()));
        Ok(parties)
    }

    /// Names in the user's documents (or in one of them) that belong to no record, those first that
    /// are in many documents and hard to tell, and how many there are. Of the whole archive only
    /// the ones worth a question: analysis found them, they could be a record's, or they are in a
    /// few documents.
    pub async fn unsettled_names(
        &self,
        user_id: Uuid,
        document_id: Option<Uuid>,
        only: Option<PartyKind>,
        limit: i64,
    ) -> Result<(Vec<Mention>, i64)> {
        #[derive(FromRow)]
        struct Row {
            kind: String,
            norm: String,
            name: String,
            document_count: i64,
            ids: Vec<Uuid>,
            names: Vec<String>,
            roles: Vec<String>,
            numbers: Vec<String>,
            tentative: Option<Uuid>,
            why: Option<serde_json::Value>,
            total: i64,
        }
        let rows: Vec<Row> = sqlx::query_as(
            "WITH open AS (
             SELECT e.kind, e.norm, MODE() WITHIN GROUP (ORDER BY e.name) AS name,
                    COUNT(*) AS document_count,
                    (ARRAY_AGG(d.id ORDER BY d.created_at DESC, d.id))[1:5] AS ids,
                    (ARRAY_AGG(d.original_filename::text ORDER BY d.created_at DESC, d.id))[1:5] AS names,
                    COALESCE(ARRAY_AGG(DISTINCT e.role::text) FILTER (WHERE e.role IS NOT NULL), '{}') AS roles,
                    COALESCE(ARRAY_AGG(DISTINCT e.number) FILTER (WHERE e.number IS NOT NULL), '{}') AS numbers,
                    (ARRAY_AGG(t.id))[1] AS tentative,
                    (ARRAY_AGG(e.why ORDER BY e.bits DESC NULLS LAST))[1] AS why,
                    BOOL_OR(e.ask OR e.found ? 'ai') AS ask,
                    1 / (1 + POWER(2::float8, -LEAST(GREATEST(MAX(e.bits), -30), 30))) AS likely
             FROM document_entities e JOIN documents d ON d.id = e.document_id
             LEFT JOIN parties t ON t.id = e.party_id
             WHERE e.user_id = $1 AND e.kind IN ('person', 'organization') AND (t.id IS NULL OR t.tentative)
               AND ($2::uuid IS NULL OR e.document_id = $2)
               AND ($4::text IS NULL OR e.kind = $4)
               AND NOT EXISTS (SELECT 1 FROM party_name_rules r
                               WHERE r.user_id = $1 AND r.kind = e.kind AND r.norm = e.norm
                                 AND r.party_id IS NULL)
             GROUP BY e.kind, e.norm
             )
             SELECT kind, norm, name, document_count, ids, names, roles, numbers, tentative, why,
                    COUNT(*) OVER () AS total
             FROM open WHERE $2::uuid IS NOT NULL OR ask OR document_count >= GREATEST(
                 $5, (SELECT COUNT(*) FROM document_readings WHERE user_id = $1) / $6)
             -- Most is learned where yes and no are as likely.
             ORDER BY document_count * GREATEST(0.5, COALESCE(
                          -(likely * LN(likely) + (1 - likely) * LN(1 - likely)) / LN(2), 0)) DESC,
                      document_count DESC, norm, kind LIMIT $3",
        )
        .bind(user_id)
        .bind(document_id)
        .bind(limit)
        .bind(only.map(PartyKind::as_str))
        .bind(MIN_DOCUMENTS)
        .bind(ONE_DOCUMENT_OF)
        .fetch_all(&self.pool)
        .await?;
        let total = rows.first().map_or(0, |r| r.total);

        #[derive(FromRow)]
        struct Candidate {
            n: i64,
            #[sqlx(flatten)]
            party: PartyRow,
        }
        let (kinds, norms): (Vec<&str>, Vec<&str>) = rows
            .iter()
            .map(|r| (r.kind.as_str(), r.norm.as_str()))
            .unzip();
        let candidates: Vec<Candidate> = sqlx::query_as(
            "SELECT m.n, p.id, p.kind, p.name
             FROM unnest($2::text[], $3::text[]) WITH ORDINALITY AS m(kind, norm, n)
             JOIN (SELECT party_id, kind, norm FROM party_known_names WHERE user_id = $1) k
               ON k.kind = m.kind AND similarity(k.norm, m.norm) >= $4
             JOIN parties p ON p.id = k.party_id
             GROUP BY m.n, p.id ORDER BY m.n, MAX(similarity(k.norm, m.norm)) DESC, p.norm, p.id",
        )
        .bind(user_id)
        .bind(kinds)
        .bind(norms)
        .bind(SIMILAR)
        .fetch_all(&self.pool)
        .await?;
        let mut offered: HashMap<i64, Vec<PartyRef>> = HashMap::new();
        for c in candidates {
            let list = offered.entry(c.n).or_default();
            if list.len() < MAX_CANDIDATES {
                list.push(c.party.into());
            }
        }
        let why = rows.iter().map(|r| r.why.as_ref());
        let mut likely = self.likely_parties(user_id, why.collect()).await?;
        let mentions = rows
            .into_iter()
            .zip(1..)
            .map(|(r, n)| Mention {
                party_id: r.tentative,
                likely: std::mem::take(&mut likely[n as usize - 1]),
                kind: kind(&r.kind),
                name: r.name,
                document_count: r.document_count,
                documents: r
                    .ids
                    .into_iter()
                    .zip(r.names)
                    .map(|(id, name)| FactDocument { id, name })
                    .collect(),
                roles: r.roles,
                numbers: r.numbers,
                candidates: offered.remove(&n).unwrap_or_default(),
            })
            .collect();
        Ok((mentions, total))
    }
}
