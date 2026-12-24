//! What the user says about names, relations and records, and how often the rules were right.

use std::collections::HashMap;

use anyhow::Result;
use sqlx::{PgConnection, Postgres, Transaction};
use uuid::Uuid;

use super::super::{parties, Database};
use super::network::relation_fields;
use crate::linking::stats::{trust, Trust};
use crate::parties::catalogue::PartyKind;

/// Settles the tentative record of a name: it becomes part of `party_id`, or goes when the name
/// is nobody's. False when the name has none.
pub(in crate::db) async fn join_tentative(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    kind: PartyKind,
    name: &str,
    party_id: Option<Uuid>,
) -> Result<bool> {
    let Some(party) = party_id else {
        sqlx::query(
            "DELETE FROM parties WHERE user_id = $1 AND kind = $2 AND norm = LOWER(unaccent($3)) AND tentative",
        )
        .bind(user_id)
        .bind(kind.as_str())
        .bind(name)
        .execute(&mut **tx)
        .await?;
        return Ok(false);
    };
    note_decision(tx, user_id, kind, name, party).await?;
    let joined = sqlx::query(
        "UPDATE parties t SET tentative = FALSE, merged_into = p.id, updated_at = NOW() FROM parties p
         WHERE t.user_id = $1 AND t.kind = $2 AND t.norm = LOWER(unaccent($3)) AND t.tentative
           AND p.id = $4 AND p.user_id = $1 AND p.kind = $2 AND p.merged_into IS NULL AND p.id <> t.id",
    )
    .bind(user_id)
    .bind(kind.as_str())
    .bind(name)
    .bind(party)
    .execute(&mut **tx)
    .await?;
    Ok(joined.rows_affected() > 0)
}

/// Keeps what spoke for each record a name could be, now that the user said which one it is.
async fn note_decision(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    kind: PartyKind,
    name: &str,
    party: Uuid,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO match_decisions (user_id, document_id, kind, norm, party_id, same, clues)
         SELECT e.user_id, e.document_id, e.kind, e.norm, p.id, p.id = $4, c->'reasons'
         FROM document_entities e CROSS JOIN LATERAL jsonb_array_elements(e.why) c
         JOIN parties p ON p.id = (c->>'party_id')::uuid
         WHERE e.user_id = $1 AND e.kind = $2 AND e.norm = LOWER(unaccent($3)) AND e.settled_by IS NULL
         ON CONFLICT (document_id, kind, norm, party_id) DO UPDATE
         SET same = EXCLUDED.same, clues = EXCLUDED.clues, decided_at = NOW()",
    )
    .bind(user_id)
    .bind(kind.as_str())
    .bind(name)
    .bind(party)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Takes away proposals that say what the records already say, or what the user rejected, in
/// whichever direction it is recorded, and what analysis says that a rule read too.
pub(in crate::db) async fn drop_repeated(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    document_id: Uuid,
) -> Result<()> {
    sqlx::query(
        "WITH proposed AS (
             SELECT f.id, f.origin, f.field, f.created_at, s.party_id AS subject, o.party_id AS object
             FROM party_facts f
             JOIN document_entities s ON s.document_id = $1 AND s.kind = f.subject_kind AND s.norm = f.subject_norm
             JOIN document_entities o ON o.document_id = $1 AND o.norm = f.norm AND o.party_id IS NOT NULL
             WHERE f.document_id = $1 AND f.status = 'proposed' AND s.party_id IS NOT NULL
         )
         DELETE FROM party_facts f USING proposed p
         WHERE f.id = p.id AND (
             EXISTS (SELECT 1 FROM proposed r
                     WHERE r.id <> p.id AND stated_as(r.field, r.subject::text, r.object::text)
                                            = stated_as(p.field, p.subject::text, p.object::text)
                       AND (r.origin = 'rule' AND p.origin <> 'rule'
                            OR r.origin = p.origin AND (r.created_at, r.id) < (p.created_at, p.id)))
             OR EXISTS (SELECT 1 FROM party_facts k
                        JOIN parties a ON a.id = k.party_id JOIN parties b ON b.id = k.related_party_id
                        WHERE k.user_id = $2 AND k.status <> 'proposed'
                          AND COALESCE(a.merged_into, a.id) IN (p.subject, p.object)
                          AND stated_as(k.field, COALESCE(a.merged_into, a.id)::text,
                                        COALESCE(b.merged_into, b.id)::text)
                              = stated_as(p.field, p.subject::text, p.object::text)))",
    )
    .bind(document_id)
    .bind(user_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// How far each rule has shown to be right: counted from what the user decided.
pub(super) async fn rules_trusted(
    connection: &mut PgConnection,
    user_id: Uuid,
) -> Result<HashMap<String, Trust>> {
    let decided: Vec<(String, i64, i64)> = sqlx::query_as(
        "SELECT rule_key, COUNT(*) FILTER (WHERE status = 'accepted'),
                COUNT(*) FILTER (WHERE status = 'rejected')
         FROM party_facts WHERE user_id = $1 AND rule_key IS NOT NULL AND status <> 'proposed'
         GROUP BY rule_key",
    )
    .bind(user_id)
    .fetch_all(connection)
    .await?;
    let judge =
        |(rule, right, wrong): (String, i64, i64)| (rule, trust(right as u64, wrong as u64));
    Ok(decided.into_iter().map(judge).collect())
}

impl Database {
    /// Makes the tentative record of a name one like any other. `None` when the name has none.
    pub async fn confirm_name(
        &self,
        user_id: Uuid,
        kind: PartyKind,
        name: &str,
    ) -> Result<Option<Uuid>> {
        let mut tx = self.pool.begin().await?;
        parties::lock_records(&mut tx, user_id).await?;
        let id: Option<Uuid> = sqlx::query_scalar(
            "UPDATE parties SET tentative = FALSE, name = $3, updated_at = NOW()
             WHERE user_id = $1 AND kind = $2 AND norm = LOWER(unaccent($3)) AND tentative RETURNING id",
        )
        .bind(user_id)
        .bind(kind.as_str())
        .bind(name)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        if id.is_some() {
            let documents: Vec<Uuid> = sqlx::query_scalar(
                "SELECT document_id FROM document_entities WHERE user_id = $1 AND party_id = $2",
            )
            .bind(user_id)
            .bind(id)
            .fetch_all(&self.pool)
            .await?;
            self.settle_or_queue(user_id, documents).await?;
        }
        Ok(id)
    }

    /// Gives proposals the records their paper means, so that they can be accepted: whoever a
    /// name without a record stands for gets one.
    pub async fn ground_proposals(&self, user_id: Uuid, facts: &[Uuid]) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        parties::lock_records(&mut tx, user_id).await?;
        sqlx::query(
            "UPDATE party_facts f SET party_id = e.party_id FROM document_entities e
             WHERE f.id = ANY($2) AND f.user_id = $1 AND f.status = 'proposed' AND f.party_id IS NULL
               AND e.document_id = f.document_id AND e.kind = f.subject_kind AND e.norm = f.subject_norm
               AND e.party_id IS NOT NULL",
        )
        .bind(user_id)
        .bind(facts)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE party_facts f SET related_party_id = e.party_id
             FROM document_entities e JOIN parties o ON o.id = e.party_id
             WHERE f.id = ANY($2) AND f.user_id = $1 AND f.status = 'proposed'
               AND f.related_party_id IS NULL AND f.field = ANY($3)
               AND e.document_id = f.document_id AND e.norm = f.norm
               AND e.kind IN ('person', 'organization') AND e.party_id <> f.party_id",
        )
        .bind(user_id)
        .bind(facts)
        .bind(relation_fields())
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// How far each rule that read relations has shown to be right with this user.
    pub async fn rule_trust(&self, user_id: Uuid) -> Result<HashMap<String, Trust>> {
        let mut connection = self.pool.acquire().await?;
        rules_trusted(&mut connection, user_id).await
    }

    /// Takes away proposals of what was just rejected in one paper and stands in others too, and
    /// all that rules that were wrong too often still propose.
    pub async fn drop_rejected(&self, user_id: Uuid, rejected: &[Uuid]) -> Result<()> {
        sqlx::query(
            "DELETE FROM party_facts f USING party_facts r
             WHERE r.id = ANY($2) AND r.user_id = $1 AND r.status = 'rejected'
               AND f.user_id = $1 AND f.status = 'proposed'
               AND f.subject_norm IS NOT NULL AND r.subject_norm IS NOT NULL AND r.norm <> ''
               AND stated_as(f.field, f.subject_norm, f.norm) = stated_as(r.field, r.subject_norm, r.norm)",
        )
        .bind(user_id)
        .bind(rejected)
        .execute(&self.pool)
        .await?;
        let trust = self.rule_trust(user_id).await?;
        let off = trust.iter().filter(|(_, trust)| **trust == Trust::Off);
        let off: Vec<&str> = off.map(|(rule, _)| rule.as_str()).collect();
        sqlx::query(
            "DELETE FROM party_facts WHERE user_id = $1 AND status = 'proposed' AND rule_key = ANY($2)",
        )
        .bind(user_id)
        .bind(off)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The record of the user.
    pub async fn self_party(&self, user_id: Uuid) -> Result<Option<Uuid>> {
        Ok(sqlx::query_scalar(
            "SELECT COALESCE(merged_into, id) FROM parties WHERE user_id = $1 AND is_self",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?)
    }

    /// Says which person the user is, or that none is. False when it is no person of theirs.
    pub async fn set_self_party(&self, user_id: Uuid, party: Option<Uuid>) -> Result<bool> {
        let mut tx = self.pool.begin().await?;
        parties::lock_records(&mut tx, user_id).await?;
        sqlx::query("UPDATE parties SET is_self = FALSE WHERE user_id = $1 AND is_self")
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        if let Some(party) = party {
            let set = sqlx::query(
                "UPDATE parties SET is_self = TRUE WHERE id = $2 AND user_id = $1 AND kind = 'person'
                   AND merged_into IS NULL AND NOT tentative",
            )
            .bind(user_id)
            .bind(party)
            .execute(&mut *tx)
            .await?;
            if set.rows_affected() == 0 {
                return Ok(false);
            }
        }
        tx.commit().await?;
        Ok(true)
    }

    /// Leaves a record out of every diagram, or puts it back.
    pub async fn set_off_diagram(&self, user_id: Uuid, party: Uuid, off: bool) -> Result<bool> {
        let set = sqlx::query(
            "UPDATE parties SET off_diagram = $3 WHERE id = $2 AND user_id = $1 AND merged_into IS NULL",
        )
        .bind(user_id)
        .bind(party)
        .bind(off)
        .execute(&self.pool)
        .await?;
        Ok(set.rows_affected() > 0)
    }
}
