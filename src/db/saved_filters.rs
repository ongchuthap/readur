//! Filters kept under a name.

use anyhow::Result;
use sqlx::types::Json;
use uuid::Uuid;

use super::Database;
use crate::models::saved_filter::{SavedFilter, SavedQuery};

/// The most filters a user keeps; each one is counted whenever they are listed.
pub const MAX_SAVED_FILTERS: i64 = 100;

const FIELDS: &str = "id, name, query, created_at, updated_at";

#[derive(sqlx::FromRow)]
struct Row {
    id: Uuid,
    name: String,
    query: Json<SavedQuery>,
    created_at: chrono::DateTime<chrono::Utc>,
    updated_at: chrono::DateTime<chrono::Utc>,
}

impl From<Row> for SavedFilter {
    fn from(row: Row) -> Self {
        SavedFilter {
            id: row.id,
            name: row.name,
            query: row.query.0,
            document_count: None,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

#[derive(Debug)]
pub enum FilterWrite {
    Saved(SavedFilter),
    NotFound,
    NameTaken,
    TooMany,
}

impl Database {
    /// The user's saved filters by name, not counted.
    pub async fn list_saved_filters(&self, user_id: Uuid) -> Result<Vec<SavedFilter>> {
        let sql = format!(
            "SELECT {FIELDS} FROM saved_filters WHERE user_id = $1 ORDER BY LOWER(name), id"
        );
        let rows: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(user_id)
            .fetch_all(&self.pool)
            .await?;
        Ok(rows.into_iter().map(SavedFilter::from).collect())
    }

    pub async fn saved_filter(&self, user_id: Uuid, id: Uuid) -> Result<Option<SavedFilter>> {
        let sql = format!("SELECT {FIELDS} FROM saved_filters WHERE id = $1 AND user_id = $2");
        let row: Option<Row> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(id)
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.map(SavedFilter::from))
    }

    pub async fn create_saved_filter(
        &self,
        user_id: Uuid,
        name: &str,
        query: &SavedQuery,
    ) -> Result<FilterWrite> {
        let sql = format!(
            "INSERT INTO saved_filters (user_id, name, query)
             SELECT $1, $2, $3
             WHERE (SELECT COUNT(*) FROM saved_filters WHERE user_id = $1) < {MAX_SAVED_FILTERS}
             RETURNING {FIELDS}"
        );
        let saved = sqlx::query_as::<_, Row>(sqlx::AssertSqlSafe(sql))
            .bind(user_id)
            .bind(name)
            .bind(Json(query))
            .fetch_optional(&self.pool)
            .await;
        written(saved, FilterWrite::TooMany)
    }

    /// Changes the name, the filter or both.
    pub async fn update_saved_filter(
        &self,
        user_id: Uuid,
        id: Uuid,
        name: Option<&str>,
        query: Option<&SavedQuery>,
    ) -> Result<FilterWrite> {
        let sql = format!(
            "UPDATE saved_filters SET name = COALESCE($3, name), query = COALESCE($4, query),
                 updated_at = NOW()
             WHERE id = $1 AND user_id = $2 RETURNING {FIELDS}"
        );
        let saved = sqlx::query_as::<_, Row>(sqlx::AssertSqlSafe(sql))
            .bind(id)
            .bind(user_id)
            .bind(name)
            .bind(query.map(Json))
            .fetch_optional(&self.pool)
            .await;
        written(saved, FilterWrite::NotFound)
    }

    /// Forgets a filter; the documents it found are untouched. False when there was none.
    pub async fn delete_saved_filter(&self, user_id: Uuid, id: Uuid) -> Result<bool> {
        let deleted = sqlx::query("DELETE FROM saved_filters WHERE id = $1 AND user_id = $2")
            .bind(id)
            .bind(user_id)
            .execute(&self.pool)
            .await?;
        Ok(deleted.rows_affected() > 0)
    }
}

/// `none` is what it means that no row was written.
fn written(row: sqlx::Result<Option<Row>>, none: FilterWrite) -> Result<FilterWrite> {
    match row {
        Ok(Some(row)) => Ok(FilterWrite::Saved(row.into())),
        Ok(None) => Ok(none),
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => Ok(FilterWrite::NameTaken),
        Err(e) => Err(e.into()),
    }
}
