//! Rules and the documents each was applied to.

use anyhow::Result;
use sqlx::types::Json;
use sqlx::{Postgres, QueryBuilder, Transaction};
use uuid::Uuid;

use super::{knowledge, Database};
use crate::knowledge::name_template::{self, NameFacts};
use crate::models::rule::{CreateRule, Rule, RuleActions, UpdateRule};
use crate::models::saved_filter::SavedQuery;
use crate::models::{FuzzyThreshold, SearchMode, SearchRequest};

/// The most rules a user keeps; each is looked at again and again.
pub const MAX_RULES: i64 = 100;
/// After this long a model that has still not read a document is not waited for.
const LONGEST_WAIT_HOURS: i32 = 24;

const FIELDS: &str = "r.id, r.user_id, r.name, r.query, r.actions, r.enabled, r.since, r.redo_at,
     r.created_at, r.updated_at,
     (SELECT COUNT(*) FROM rule_runs u WHERE u.rule_id = r.id) AS applied_count,
     (SELECT MAX(u.applied_at) FROM rule_runs u WHERE u.rule_id = r.id) AS last_applied_at";

#[derive(sqlx::FromRow)]
struct Row {
    id: Uuid,
    user_id: Uuid,
    name: String,
    query: Json<SavedQuery>,
    actions: Json<RuleActions>,
    enabled: bool,
    since: Option<chrono::DateTime<chrono::Utc>>,
    redo_at: Option<chrono::DateTime<chrono::Utc>>,
    created_at: chrono::DateTime<chrono::Utc>,
    updated_at: chrono::DateTime<chrono::Utc>,
    applied_count: i64,
    last_applied_at: Option<chrono::DateTime<chrono::Utc>>,
}

impl From<Row> for Rule {
    fn from(row: Row) -> Self {
        Rule {
            id: row.id,
            name: row.name,
            query: row.query.0,
            actions: row.actions.0,
            enabled: row.enabled,
            existing: row.since.is_none(),
            running: row.redo_at.is_some(),
            applied_count: row.applied_count,
            last_applied_at: row.last_applied_at,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

/// A rule at work.
#[derive(Debug)]
pub struct ActiveRule {
    pub id: Uuid,
    pub user_id: Uuid,
    pub name: String,
    pub query: SavedQuery,
    pub actions: RuleActions,
    since: Option<chrono::DateTime<chrono::Utc>>,
    redo_at: Option<chrono::DateTime<chrono::Utc>>,
}

impl From<Row> for ActiveRule {
    fn from(row: Row) -> Self {
        ActiveRule {
            id: row.id,
            user_id: row.user_id,
            name: row.name,
            query: row.query.0,
            actions: row.actions.0,
            since: row.since,
            redo_at: row.redo_at,
        }
    }
}

#[derive(Debug)]
pub enum RuleWrite {
    Saved(Rule),
    NotFound,
    NameTaken,
    TooMany,
}

/// A document a rule was applied to, as it is called afterwards.
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct Applied {
    pub document_id: Uuid,
    pub name: String,
    pub due_date: Option<chrono::NaiveDate>,
}

/// A document with what its name can be made from.
#[derive(sqlx::FromRow)]
struct Nameable {
    id: Uuid,
    /// Somebody gave it its name.
    named: bool,
    #[sqlx(flatten)]
    facts: NameFacts,
}

const NAMEABLE: &str = "SELECT d.id, d.original_filename AS name,
        COALESCE(p.source_filename, d.original_filename) AS arrived_as,
        s.document_type, s.document_number, s.correspondent, s.signer,
        COALESCE(s.subject, s.summary) AS subject, s.document_date, s.due_date,
        'name' = ANY(COALESCE(p.locked_fields, '{}')) AND NOT EXISTS (
            SELECT 1 FROM rule_runs u
            WHERE u.document_id = d.id AND u.renamed_to = d.original_filename) AS named
     FROM documents d
     JOIN document_details s ON s.document_id = d.id
     LEFT JOIN document_profiles p ON p.document_id = d.id
     WHERE d.id = ANY($1) ORDER BY d.created_at DESC, d.id";

impl Database {
    /// The user's rules, the oldest first: the order they are applied in.
    pub async fn list_rules(&self, user_id: Uuid) -> Result<Vec<Rule>> {
        let sql = format!(
            "SELECT {FIELDS} FROM rules r WHERE r.user_id = $1 ORDER BY r.created_at, r.id"
        );
        let rows: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(user_id)
            .fetch_all(&self.pool)
            .await?;
        Ok(rows.into_iter().map(Rule::from).collect())
    }

    pub async fn rule(&self, user_id: Uuid, id: Uuid) -> Result<Option<Rule>> {
        let sql = format!("SELECT {FIELDS} FROM rules r WHERE r.id = $1 AND r.user_id = $2");
        let row: Option<Row> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(id)
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.map(Rule::from))
    }

    pub async fn create_rule(&self, user_id: Uuid, new: &CreateRule) -> Result<RuleWrite> {
        let sql = format!(
            "INSERT INTO rules AS r (user_id, name, query, actions, enabled, since)
             SELECT $1, $2, $3, $4, $5, CASE WHEN $6 THEN NULL ELSE NOW() END
             WHERE (SELECT COUNT(*) FROM rules WHERE user_id = $1) < {MAX_RULES}
             RETURNING {FIELDS}"
        );
        let saved = sqlx::query_as::<_, Row>(sqlx::AssertSqlSafe(sql))
            .bind(user_id)
            .bind(&new.name)
            .bind(Json(&new.query))
            .bind(Json(&new.actions))
            .bind(new.enabled.unwrap_or(true))
            .bind(new.existing.unwrap_or(false))
            .fetch_optional(&self.pool)
            .await;
        written(saved, RuleWrite::TooMany)
    }

    pub async fn update_rule(
        &self,
        user_id: Uuid,
        id: Uuid,
        change: &UpdateRule,
    ) -> Result<RuleWrite> {
        let sql = format!(
            "UPDATE rules r SET name = COALESCE($3, name), query = COALESCE($4, query),
                 actions = COALESCE($5, actions), enabled = COALESCE($6, enabled),
                 since = CASE $7 WHEN TRUE THEN NULL WHEN FALSE THEN COALESCE(since, NOW())
                         ELSE since END,
                 updated_at = NOW()
             WHERE r.id = $1 AND r.user_id = $2 RETURNING {FIELDS}"
        );
        let saved = sqlx::query_as::<_, Row>(sqlx::AssertSqlSafe(sql))
            .bind(id)
            .bind(user_id)
            .bind(&change.name)
            .bind(change.query.as_ref().map(Json))
            .bind(change.actions.as_ref().map(Json))
            .bind(change.enabled)
            .bind(change.existing)
            .fetch_optional(&self.pool)
            .await;
        written(saved, RuleWrite::NotFound)
    }

    /// Forgets a rule; what it did stays. False when there was none.
    pub async fn delete_rule(&self, user_id: Uuid, id: Uuid) -> Result<bool> {
        let deleted = sqlx::query("DELETE FROM rules WHERE id = $1 AND user_id = $2")
            .bind(id)
            .bind(user_id)
            .execute(&self.pool)
            .await?;
        Ok(deleted.rows_affected() > 0)
    }

    /// Has a rule go through every document that matches now, those it was already applied to
    /// included.
    pub async fn redo_rule(&self, user_id: Uuid, id: Uuid) -> Result<Option<Rule>> {
        let sql = format!(
            "UPDATE rules r SET redo_at = NOW() WHERE r.id = $1 AND r.user_id = $2 RETURNING {FIELDS}"
        );
        let row: Option<Row> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(id)
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.map(Rule::from))
    }

    /// Every user's rules that are at work: those switched on, and those going through all
    /// documents because somebody asked.
    pub async fn active_rules(&self) -> Result<Vec<ActiveRule>> {
        let sql = format!(
            "SELECT {FIELDS} FROM rules r WHERE r.enabled OR r.redo_at IS NOT NULL
             ORDER BY r.created_at, r.id"
        );
        let rows: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .fetch_all(&self.pool)
            .await?;
        Ok(rows.into_iter().map(ActiveRule::from).collect())
    }

    /// Documents a rule is still to be applied to: those that match, whose text was read and
    /// looked through, and that it was not applied to yet.
    pub async fn due_for_rule(&self, rule: &ActiveRule, limit: i64) -> Result<Vec<Uuid>> {
        let request = rule.query.request(1, 0);
        let fuzzy = self.fuzzy_threshold(rule.user_id, &request).await?;
        self.search_ids(rule.user_id, &request, fuzzy, limit, |query| {
            query.push(
                " AND COALESCE(documents.ocr_status, '') NOT IN ('pending', 'processing')
                  AND NOT EXISTS (SELECT 1 FROM document_readings w
                      WHERE w.document_id = documents.id AND w.due IS NOT NULL AND w.attempts < ",
            );
            query.push_bind(super::linking::MAX_ATTEMPTS);
            query.push(
                ") AND NOT EXISTS (SELECT 1 FROM ai_jobs j WHERE j.document_id = documents.id
                      AND j.status IN ('pending', 'processing')
                      AND documents.created_at > NOW() - make_interval(hours => ",
            );
            query.push_bind(LONGEST_WAIT_HOURS);
            query.push(")) AND NOT EXISTS (SELECT 1 FROM rule_runs u WHERE u.rule_id = ");
            query.push_bind(rule.id);
            query.push(" AND u.document_id = documents.id");
            if let Some(redo_at) = rule.redo_at {
                query.push(" AND u.applied_at >= ");
                query.push_bind(redo_at);
            }
            query.push(")");
            if let (Some(since), None) = (rule.since, rule.redo_at) {
                query.push(" AND documents.created_at >= ");
                query.push_bind(since);
            }
        })
        .await
    }

    /// The cutoff a search of this user's runs with; only fuzzy ones look it up.
    async fn fuzzy_threshold(
        &self,
        user_id: Uuid,
        request: &SearchRequest,
    ) -> Result<FuzzyThreshold> {
        if !matches!(request.search_mode, Some(SearchMode::Fuzzy)) {
            return Ok(FuzzyThreshold::default());
        }
        let setting = self.get_fuzzy_search_threshold(user_id).await?;
        Ok(FuzzyThreshold::from_setting(setting))
    }

    /// Applies a rule to documents of its user, all of it or none. Returns those that still exist.
    pub async fn apply_rule(&self, rule: &ActiveRule, documents: &[Uuid]) -> Result<Vec<Applied>> {
        let mut tx = self.pool.begin().await?;
        let documents: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM documents WHERE id = ANY($1) AND user_id = $2 ORDER BY id FOR UPDATE",
        )
        .bind(documents)
        .bind(rule.user_id)
        .fetch_all(&mut *tx)
        .await?;
        add_labels(&mut tx, rule, &documents).await?;
        add_to_groups(&mut tx, rule, &documents).await?;
        let renamed = match &rule.actions.rename {
            Some(template) => rename_all(&mut tx, template, &documents).await?,
            None => Vec::new(),
        };
        let (renamed, names): (Vec<Uuid>, Vec<String>) = renamed.into_iter().unzip();
        sqlx::query(
            "INSERT INTO rule_runs (rule_id, document_id, renamed_to)
             SELECT $1, id, n.name FROM unnest($2::uuid[]) id
             LEFT JOIN unnest($3::uuid[], $4::text[]) AS n(document_id, name) ON n.document_id = id
             ON CONFLICT (rule_id, document_id) DO UPDATE SET applied_at = NOW(),
                 renamed_to = COALESCE(EXCLUDED.renamed_to, rule_runs.renamed_to)",
        )
        .bind(rule.id)
        .bind(&documents)
        .bind(renamed)
        .bind(names)
        .execute(&mut *tx)
        .await?;
        let applied = sqlx::query_as(
            "SELECT d.id AS document_id, d.original_filename AS name, s.due_date FROM documents d
             JOIN document_details s ON s.document_id = d.id
             WHERE d.id = ANY($1) ORDER BY s.due_date, d.created_at, d.id",
        )
        .bind(&documents)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(applied)
    }

    /// A rule that went through every document goes back to waiting for new ones, unless it was
    /// started again meanwhile.
    pub async fn finish_redo(&self, rule: &ActiveRule) -> Result<()> {
        sqlx::query("UPDATE rules SET redo_at = NULL WHERE id = $1 AND redo_at = $2")
            .bind(rule.id)
            .bind(rule.redo_at)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// What `template` would call these documents: id, name now, new name where it changes.
    pub async fn names_by_template(
        &self,
        template: Option<&str>,
        documents: &[Uuid],
    ) -> Result<Vec<(Uuid, String, Option<String>)>> {
        let rows: Vec<Nameable> = sqlx::query_as(NAMEABLE)
            .bind(documents)
            .fetch_all(&self.pool)
            .await?;
        Ok(rows
            .into_iter()
            .map(|row| {
                let wanted = template.and_then(|t| new_name(t, &row));
                (row.id, row.facts.name, wanted)
            })
            .collect())
    }
}

/// Somebody set another deadline, so the rules that watch it are for this document again.
pub(super) async fn remind_again(
    tx: &mut Transaction<'_, Postgres>,
    document_id: Uuid,
) -> Result<()> {
    sqlx::query(
        "DELETE FROM rule_runs u USING rules r
         WHERE r.id = u.rule_id AND u.document_id = $1
           AND r.query->'filters'->>'due_within_days' IS NOT NULL",
    )
    .bind(document_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// `none` is what it means that no row was written.
fn written(row: sqlx::Result<Option<Row>>, none: RuleWrite) -> Result<RuleWrite> {
    match row {
        Ok(Some(row)) => Ok(RuleWrite::Saved(row.into())),
        Ok(None) => Ok(none),
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => Ok(RuleWrite::NameTaken),
        Err(e) => Err(e.into()),
    }
}

/// Labels deleted since the rule was made are skipped.
async fn add_labels(
    tx: &mut Transaction<'_, Postgres>,
    rule: &ActiveRule,
    documents: &[Uuid],
) -> Result<()> {
    if rule.actions.label_ids.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO document_labels (document_id, label_id, assigned_by, origin)
         SELECT d.id, l.id, $3, 'rule' FROM unnest($1::uuid[]) AS d(id)
         CROSS JOIN (SELECT id FROM labels WHERE id = ANY($2) AND user_id = $3
                     ORDER BY id FOR KEY SHARE) l
         WHERE NOT EXISTS (SELECT 1 FROM document_label_removals r
                           WHERE r.document_id = d.id AND r.label_id = l.id)
         ON CONFLICT (document_id, label_id) DO NOTHING",
    )
    .bind(documents)
    .bind(&rule.actions.label_ids)
    .bind(rule.user_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn add_to_groups(
    tx: &mut Transaction<'_, Postgres>,
    rule: &ActiveRule,
    documents: &[Uuid],
) -> Result<()> {
    if rule.actions.group_ids.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO document_group_items (group_id, document_id)
         SELECT g.id, d.id FROM unnest($1::uuid[]) AS d(id)
         CROSS JOIN (SELECT id FROM document_groups WHERE id = ANY($2) AND user_id = $3
                     ORDER BY id FOR KEY SHARE) g
         ON CONFLICT DO NOTHING",
    )
    .bind(documents)
    .bind(&rule.actions.group_ids)
    .bind(rule.user_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Not for a document somebody named; one that a rule named is.
fn new_name(template: &str, document: &Nameable) -> Option<String> {
    name_template::render(template, &document.facts)
        .filter(|name| !document.named && *name != document.facts.name)
}

/// Names the documents by the template and keeps analysis from naming them again.
async fn rename_all(
    tx: &mut Transaction<'_, Postgres>,
    template: &str,
    documents: &[Uuid],
) -> Result<Vec<(Uuid, String)>> {
    let rows: Vec<Nameable> = sqlx::query_as(NAMEABLE)
        .bind(documents)
        .fetch_all(&mut **tx)
        .await?;
    let mut renamed = Vec::new();
    for row in rows {
        let Some(name) = new_name(template, &row) else {
            continue;
        };
        knowledge::rename(tx, row.id, &name).await?;
        renamed.push((row.id, name));
    }
    let ids: Vec<Uuid> = renamed.iter().map(|(id, _)| *id).collect();
    sqlx::query(
        "UPDATE document_profiles SET locked_fields = array_append(locked_fields, 'name')
         WHERE document_id = ANY($1) AND 'name' <> ALL(locked_fields)",
    )
    .bind(ids)
    .execute(&mut **tx)
    .await?;
    Ok(renamed)
}
