//! Filters and filter values from what a document says of itself: its kind, who issued and signed
//! it, its number and the date it carries. They are read from `document_details`, the same view
//! the document shows them from.

use anyhow::Result;
use sqlx::{Postgres, QueryBuilder};
use uuid::Uuid;

use super::helpers::apply_role_based_filter;
use crate::db::sanitize::{strip_nul, strip_nul_vec};
use crate::db::Database;
use crate::models::{DocumentFilters, FacetItem, UserRole};

/// The most values a facet lists.
const MAX_FACET_VALUES: i64 = 300;

/// Appends `AND ...` for the filters on what a document says of itself, and on its name.
/// User-supplied values are only ever bound.
pub fn apply_paper_filters(query: &mut QueryBuilder<Postgres>, filters: &DocumentFilters) {
    if let Some(name) = &filters.name {
        // Every word, in any order.
        query.push(" AND NOT EXISTS (SELECT 1 FROM regexp_split_to_table(public.readur_fold(");
        query.push_bind(strip_nul(name).into_owned());
        query.push(
            "), '\\s+') AS wanted(word) \
             WHERE strpos(public.readur_fold(original_filename), wanted.word) = 0)",
        );
    }
    for (column, values) in [
        ("document_type", &filters.document_types),
        ("correspondent", &filters.correspondents),
        ("signer", &filters.signers),
    ] {
        if let Some(values) = values.as_ref().filter(|v| !v.is_empty()) {
            one_of(query, column, values);
        }
    }
    if let Some(number) = &filters.document_number {
        in_details(query);
        query.push("strpos(regexp_replace(public.readur_fold(a.document_number), '[^a-z0-9]+', '', 'g'), regexp_replace(public.readur_fold(");
        query.push_bind(strip_nul(number).into_owned());
        query.push("), '[^a-z0-9]+', '', 'g')) > 0)");
    }
    if let Some(from) = filters.dated_from {
        in_details(query);
        query.push("a.document_date >= ");
        query.push_bind(from);
        query.push(")");
    }
    if let Some(to) = filters.dated_to {
        in_details(query);
        query.push("a.document_date <= ");
        query.push_bind(to);
        query.push(")");
    }
    if let Some(days) = filters.dated_within_days {
        in_details(query);
        query.push("a.document_date BETWEEN CURRENT_DATE - ");
        query.push_bind(days);
        query.push(" AND CURRENT_DATE)");
    }
    if let Some(days) = filters.due_within_days {
        in_details(query);
        query.push("a.due_date BETWEEN CURRENT_DATE AND CURRENT_DATE + ");
        query.push_bind(days);
        query.push(")");
    }
}

/// Opens a condition on the details of a document; the caller closes the bracket.
fn in_details(query: &mut QueryBuilder<Postgres>) {
    query.push(" AND documents.id IN (SELECT a.document_id FROM document_details a WHERE ");
}

/// `column` is one of `values`. Accents tell names apart (Hùng is not Hưng), so they only stop
/// counting for a value typed without any.
fn one_of(query: &mut QueryBuilder<Postgres>, column: &'static str, values: &[String]) {
    let (plain, accented): (Vec<String>, Vec<String>) = strip_nul_vec(values)
        .into_iter()
        .partition(|v| v.is_ascii());
    in_details(query);
    query.push("(lower(a.");
    query.push(column);
    query.push(") IN (SELECT lower(v) FROM unnest(");
    query.push_bind(accented);
    query.push("::text[]) v) OR public.readur_fold(a.");
    query.push(column);
    query.push(") IN (SELECT public.readur_fold(v) FROM unnest(");
    query.push_bind(plain);
    query.push("::text[]) v)))");
}

impl Database {
    /// The values of one column of `document_details` among the documents this user sees, the
    /// commonest first. Spellings that differ in capitals count as one, shown as most have it.
    async fn detail_facets(
        &self,
        user_id: Uuid,
        role: UserRole,
        column: &'static str,
    ) -> Result<Vec<FacetItem>> {
        let mut query = QueryBuilder::<Postgres>::new(
            "SELECT mode() WITHIN GROUP (ORDER BY v), COUNT(*) FROM (SELECT a.",
        );
        query.push(column);
        query.push(
            " AS v FROM documents JOIN document_details a ON a.document_id = documents.id WHERE a.",
        );
        query.push(column);
        query.push(" <> ''");
        apply_role_based_filter(&mut query, user_id, role);
        query.push(") found GROUP BY lower(v) ORDER BY 2 DESC, 1 LIMIT ");
        query.push_bind(MAX_FACET_VALUES);
        let rows: Vec<(String, i64)> = query.build_query_as().fetch_all(&self.pool).await?;
        Ok(rows
            .into_iter()
            .map(|(value, count)| FacetItem { value, count })
            .collect())
    }

    /// Kinds of paper, issuers and signers of the documents this user sees.
    pub async fn paper_facets(&self, user_id: Uuid, role: UserRole) -> Result<[Vec<FacetItem>; 3]> {
        let (types, issuers, signers) = tokio::try_join!(
            self.detail_facets(user_id, role, "document_type"),
            self.detail_facets(user_id, role, "correspondent"),
            self.detail_facets(user_id, role, "signer"),
        )?;
        Ok([types, issuers, signers])
    }
}
