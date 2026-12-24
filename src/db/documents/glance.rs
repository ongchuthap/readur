use std::collections::HashMap;

use anyhow::Result;
use uuid::Uuid;

use crate::db::Database;
use crate::models::DocumentGlance;

#[derive(sqlx::FromRow)]
struct Row {
    id: Uuid,
    #[sqlx(flatten)]
    glance: DocumentGlance,
}

impl Database {
    /// What a card says about each of these documents besides its name.
    pub async fn glances(&self, documents: &[Uuid]) -> Result<HashMap<Uuid, DocumentGlance>> {
        if documents.is_empty() {
            return Ok(HashMap::new());
        }
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT d.id, a.document_type, a.correspondent, a.document_date, a.due_date,
                    COALESCE(p.is_photo, FALSE) AS is_photo, p.width, p.height,
                    CASE WHEN p.is_photo THEN p.taken_at END AS taken_at,
                    CASE WHEN p.is_photo THEN p.place END AS place
             FROM documents d
             JOIN document_details a ON a.document_id = d.id
             LEFT JOIN photos p ON p.document_id = d.id
             WHERE d.id = ANY($1)",
        )
        .bind(documents)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|row| (row.id, row.glance)).collect())
    }
}
