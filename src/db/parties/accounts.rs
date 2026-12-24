//! Accounts with services: what they are opened with, and which records a document mentions by
//! one.

use std::collections::HashMap;

use anyhow::Result;
use sqlx::{FromRow, PgConnection, Postgres, Transaction};
use uuid::Uuid;

use super::super::Database;
use super::facts::{StoredFact, SELECT};
use super::{fields_of, kind};
use crate::models::parties::{DocumentParty, PartyRef};
use crate::models::party_accounts::{AccountLogin, Login, LoginRole};
use crate::parties::accounts;
use crate::parties::catalogue::FieldShape;
use crate::parties::evidence::{weigh, Found, Held, Says};
use crate::parties::identifiers::MIN_IDENTIFIER_CHARS;

/// Replaces what an account is opened with.
pub(super) async fn set_logins(
    tx: &mut Transaction<'_, Postgres>,
    account: Uuid,
    logins: &[Login],
) -> Result<()> {
    sqlx::query("DELETE FROM party_account_logins WHERE account_fact_id = $1")
        .bind(account)
        .execute(&mut **tx)
        .await?;
    let (contacts, roles): (Vec<Uuid>, Vec<&str>) =
        logins.iter().map(|l| (l.fact_id, l.role.as_str())).unzip();
    sqlx::query(
        "INSERT INTO party_account_logins (account_fact_id, contact_fact_id, role)
         SELECT $1, contact, role FROM unnest($2::uuid[], $3::text[]) AS l(contact, role)
         ON CONFLICT DO NOTHING",
    )
    .bind(account)
    .bind(contacts)
    .bind(roles)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// What the numbers, links and addresses of a document say about whom it concerns.
pub(super) async fn evidence(
    connection: &mut PgConnection,
    user_id: Uuid,
    document_id: Uuid,
    text: &str,
    found: &Found,
) -> Result<Vec<(Held, Says)>> {
    #[derive(FromRow)]
    struct Row {
        party: Uuid,
        kind: String,
        names: Vec<String>,
        field: String,
        service: Option<String>,
        value: String,
        norm: String,
        number: Option<String>,
    }
    // An account that was given up before the document was written is somebody else's by then.
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT DISTINCT ON (r.id, f.service, f.norm) r.id AS party, r.kind, f.field, f.service, f.value,
                f.norm, f.number,
                ARRAY(SELECT n.name FROM party_known_names n WHERE n.party_id = r.id) AS names
         FROM party_facts f JOIN parties p ON p.id = f.party_id
         JOIN parties r ON r.id = COALESCE(p.merged_into, p.id)
         WHERE f.user_id = $1 AND f.status = 'accepted'
           AND (f.field = ANY($2) AND f.norm = ANY($4)
                OR f.field = ANY($3) AND (f.norm = ANY($4) OR f.number = ANY($4))
                   AND NOT EXISTS (SELECT 1 FROM document_profiles d
                                   WHERE d.document_id = $5 AND d.document_date > f.end_max))
         ORDER BY r.id, f.service, f.norm, f.created_at",
    )
    .bind(user_id)
    .bind(fields_of(FieldShape::Id))
    .bind(fields_of(FieldShape::Account))
    .bind(found.keys())
    .bind(document_id)
    .fetch_all(connection)
    .await?;
    let held = rows
        .into_iter()
        .map(|r| Held {
            party: r.party,
            kind: kind(&r.kind),
            names: r.names,
            field: r.field,
            service: r.service,
            value: r.value,
            norm: r.norm,
            number: r.number,
        })
        .collect();
    Ok(weigh(text, found, held))
}

impl Database {
    /// What each of `accounts` is opened with.
    pub async fn account_logins(
        &self,
        accounts: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<AccountLogin>>> {
        let rows: Vec<(Uuid, Uuid, String, String, String)> = sqlx::query_as(
            "SELECT l.account_fact_id, f.id, l.role, f.field, f.value
             FROM party_account_logins l JOIN party_facts f ON f.id = l.contact_fact_id
             WHERE l.account_fact_id = ANY($1) ORDER BY l.role, f.field, f.value, f.id",
        )
        .bind(accounts)
        .fetch_all(&self.pool)
        .await?;
        let mut logins: HashMap<Uuid, Vec<AccountLogin>> = HashMap::new();
        for (account, fact_id, role, field, value) in rows {
            let Some(role) = LoginRole::parse(&role) else {
                continue;
            };
            logins.entry(account).or_default().push(AccountLogin {
                fact_id,
                role,
                field,
                value,
            });
        }
        Ok(logins)
    }

    /// Whether all of these are phone numbers or emails recorded by the user.
    pub async fn owns_contacts(&self, user_id: Uuid, facts: &[Uuid]) -> Result<bool> {
        Ok(sqlx::query_scalar(
            "SELECT NOT EXISTS (
                 SELECT 1 FROM unnest($2::uuid[]) AS wanted(id) WHERE NOT EXISTS (
                     SELECT 1 FROM party_facts f WHERE f.id = wanted.id AND f.user_id = $1
                       AND f.field IN ('phone', 'email') AND f.party_id IS NOT NULL))",
        )
        .bind(user_id)
        .bind(facts)
        .fetch_one(&self.pool)
        .await?)
    }

    /// The user's accounts that are opened with a phone number or email, or have one of `norms`
    /// for an identifier.
    pub async fn accounts_opened_with(
        &self,
        user_id: Uuid,
        contact: Uuid,
        norms: &[String],
    ) -> Result<Vec<StoredFact>> {
        let sql = format!(
            "{SELECT} f.user_id = $1 AND f.status = 'accepted' AND f.field = ANY($4)
               AND (f.norm = ANY($3) OR f.id IN (
                       SELECT l.account_fact_id FROM party_account_logins l WHERE l.contact_fact_id = $2))
             ORDER BY p.norm, p.id, f.field, f.service, f.created_at"
        );
        Ok(sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(user_id)
            .bind(contact)
            .bind(norms)
            .bind(fields_of(FieldShape::Account))
            .fetch_all(&self.pool)
            .await?)
    }

    /// Records a document may concern: it mentions something of theirs that does not settle it.
    pub async fn suggested_parties(
        &self,
        user_id: Uuid,
        document_id: Uuid,
    ) -> Result<Vec<DocumentParty>> {
        let mut connection = self.pool.acquire().await?;
        let text: Option<String> = sqlx::query_scalar(
            "SELECT COALESCE(NULLIF(ocr_text, ''), content, '') FROM documents WHERE id = $1 AND user_id = $2",
        )
        .bind(document_id)
        .bind(user_id)
        .fetch_optional(&mut *connection)
        .await?;
        let text = text.unwrap_or_default();
        let found = Found::in_text(&text);
        let evidence = evidence(&mut connection, user_id, document_id, &text, &found).await?;
        let settled: Vec<Uuid> = sqlx::query_scalar(
            "SELECT COALESCE(p.merged_into, p.id) FROM document_parties l JOIN parties p ON p.id = l.party_id
             WHERE l.document_id = $1",
        )
        .bind(document_id)
        .fetch_all(&mut *connection)
        .await?;
        let mut suggested: Vec<DocumentParty> = Vec::new();
        for (held, _) in evidence {
            let known = suggested.iter().any(|s| s.party.id == held.party);
            if known || settled.contains(&held.party) {
                continue;
            }
            let name: String = sqlx::query_scalar("SELECT name FROM parties WHERE id = $1")
                .bind(held.party)
                .fetch_one(&mut *connection)
                .await?;
            suggested.push(DocumentParty {
                party: PartyRef {
                    id: held.party,
                    kind: held.kind,
                    name,
                },
                roles: Vec::new(),
                printed_name: None,
                origin: "auto".into(),
                reason: Some(held.reason()),
            });
        }
        Ok(suggested)
    }

    /// Looks for the service of every account recorded before services were, and for the form it is
    /// compared in. Its value stays as it was written.
    pub async fn read_recorded_accounts(&self) -> Result<usize> {
        let unread: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
            "SELECT id, value, issuer FROM party_facts WHERE details IS NULL AND field = ANY($1)",
        )
        .bind(fields_of(FieldShape::Account))
        .fetch_all(&self.pool)
        .await?;
        for (id, value, issuer) in &unread {
            let value = Some(value.as_str()).filter(|v| !v.trim().is_empty());
            let account = accounts::read(None, issuer.as_deref(), value).unwrap_or_default();
            sqlx::query(
                "UPDATE party_facts SET details = '{}', service = $2, norm = COALESCE($3, norm)
             WHERE id = $1 AND details IS NULL",
            )
            .bind(id)
            .bind(account.service.map(|s| &s.key))
            .bind(account.identity.map(|i| i.norm))
            .execute(&self.pool)
            .await?;
        }
        Ok(unread.len())
    }

    /// What finds the documents that mention a number or account of `party_id`, as patterns.
    pub(super) async fn printed_numbers(&self, party_id: Uuid) -> Result<Vec<String>> {
        const SHORTEST_ACCOUNT: i32 = 5;
        let sql = format!(
            "SELECT DISTINCT n.printed FROM party_facts f
             CROSS JOIN LATERAL (VALUES (f.norm), (f.number)) AS n(printed)
             WHERE f.party_id IN {} AND f.status = 'accepted' AND (
                 f.field = ANY($2) AND n.printed = f.norm AND length(n.printed) >= $4
                 OR f.field = ANY($3) AND length(n.printed) >= $5)",
            super::MEMBERS
        );
        let numbers: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .bind(party_id)
            .bind(fields_of(FieldShape::Id))
            .bind(fields_of(FieldShape::Account))
            .bind(MIN_IDENTIFIER_CHARS as i32)
            .bind(SHORTEST_ACCOUNT)
            .fetch_all(&self.pool)
            .await?;
        Ok(numbers
            .iter()
            .filter_map(|n| crate::parties::evidence::printed_pattern(n))
            .collect())
    }
}
