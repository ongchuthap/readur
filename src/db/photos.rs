//! What is known about pictures. Every query is scoped to the owner.

use anyhow::Result;
use chrono::{DateTime, NaiveDateTime, Utc};
use sqlx::{FromRow, Postgres, QueryBuilder, Transaction};
use uuid::Uuid;

use super::sanitize::{strip_nul, ToDb};
use super::Database;
use crate::models::photos::{
    ChangePhotos, Photo, PhotoAlbum, PhotoCluster, PhotoFace, PhotoFilter, PhotoMonth, PhotoStatus,
};
use crate::photos::faces::Face;
use crate::photos::look::PAPER_WORDS;
use crate::places::Place;

/// A worker that has not finished by then is gone.
const CLAIM_EXPIRY_MINUTES: i32 = 15;
/// With a pause after each that grows from a minute to nine.
pub const MAX_ATTEMPTS: i32 = 4;
/// Attempts of a picture that stopped the server each time, which is never tried again by itself.
const GAVE_UP: i32 = 100;

const PHOTO: &str =
    "p.document_id AS id, d.original_filename AS name, p.taken_at, p.width, p.height,
     p.lat, p.lon, p.favorite, p.status,
     CASE WHEN p.region IS NULL OR p.region = p.place THEN p.place
          ELSE p.place || ', ' || p.region END AS place";

/// A picture to be read.
#[derive(Debug, Clone, FromRow)]
pub struct PhotoJob {
    pub document_id: Uuid,
    pub user_id: Uuid,
    pub name: String,
    pub file_path: String,
    pub attempts: i32,
    /// Look for faces too.
    pub wants_faces: bool,
    /// Someone said that it is a photo, whatever it looks like.
    pub said_photo: bool,
    /// The oldest time the file itself carries.
    pub file_time: DateTime<Utc>,
}

/// What a picture turned out to be.
#[derive(Debug, Clone)]
pub struct PhotoRead {
    pub taken_at: NaiveDateTime,
    pub taken_from: &'static str,
    pub width: i32,
    pub height: i32,
    pub position: Option<(f64, f64)>,
    pub place: Option<Place>,
    pub camera: Option<String>,
    pub details: serde_json::Value,
    pub looks_like_paper: bool,
    /// `None` when they were not looked for.
    pub faces: Option<Vec<Face>>,
}

/// The part of a detail page that is not the photo itself.
#[derive(Debug, Clone, FromRow)]
pub struct PhotoExtra {
    pub is_photo: bool,
    pub taken_from: String,
    pub location_from: Option<String>,
    pub country: Option<String>,
    pub camera: Option<String>,
    pub details: serde_json::Value,
    pub file_size: i64,
    pub mime_type: String,
    pub summary: Option<String>,
    pub error: Option<String>,
    pub faces_read: bool,
}

/// West, south, east, north, in degrees.
pub type Bounds = [f64; 4];

/// "2024-05-15T14:30:22_<id>": where a page ended.
pub type Cursor = (NaiveDateTime, Uuid);

/// Adds the conditions of `filter` to a query over `photos p JOIN documents d`.
fn push_filter(
    q: &mut QueryBuilder<Postgres>,
    user_id: Uuid,
    filter: &PhotoFilter,
    bounds: Option<Bounds>,
) {
    q.push(" WHERE p.user_id = ").push_bind(user_id);
    q.push(" AND p.is_photo = ").push_bind(!filter.papers);
    if let Some(from) = filter.from {
        q.push(" AND p.taken_at >= ").push_bind(from);
    }
    if let Some(to) = filter.to {
        q.push(" AND p.taken_at < ").push_bind(to).push(" + 1");
    }
    if let Some(party) = filter.party_id {
        q.push(
            " AND EXISTS (SELECT 1 FROM document_parties l JOIN parties m ON m.id = l.party_id
                 WHERE l.document_id = p.document_id AND NOT l.dismissed AND (m.id = ",
        );
        q.push_bind(party).push(" OR m.merged_into = ");
        q.push_bind(party).push("))");
    }
    if let Some(group) = filter.face_group_id {
        q.push(" AND EXISTS (SELECT 1 FROM faces f WHERE f.document_id = p.document_id AND f.group_id = ");
        q.push_bind(group).push(")");
    }
    if let Some(album) = filter.album_id {
        q.push(" AND EXISTS (SELECT 1 FROM document_group_items i WHERE i.document_id = p.document_id AND i.group_id = ");
        q.push_bind(album).push(")");
    }
    if let Some(favorite) = filter.favorite {
        q.push(" AND p.favorite = ").push_bind(favorite);
    }
    if let Some(located) = filter.located {
        q.push(" AND (p.lat IS NOT NULL) = ").push_bind(located);
    }
    if let Some(bounds) = bounds {
        push_bounds(q, bounds);
    }
    for word in filter
        .query
        .as_deref()
        .unwrap_or_default()
        .split_whitespace()
        .take(8)
    {
        push_word(q, word);
    }
}

fn push_bounds(q: &mut QueryBuilder<Postgres>, [west, south, east, north]: Bounds) {
    q.push(" AND p.lat BETWEEN ").push_bind(south);
    q.push(" AND ").push_bind(north);
    q.push(" AND p.lon ");
    // Across the date line, east lies to the west.
    q.push(if west <= east {
        "BETWEEN "
    } else {
        "NOT BETWEEN "
    });
    q.push_bind(west.min(east));
    q.push(" AND ").push_bind(west.max(east));
}

/// The word stands somewhere in what is known about the photo.
fn push_word(q: &mut QueryBuilder<Postgres>, word: &str) {
    q.push(
        " AND strpos(LOWER(unaccent(concat_ws(' ', d.original_filename, p.place, p.region, p.camera,
             (SELECT x.summary FROM document_profiles x WHERE x.document_id = p.document_id),
             (SELECT string_agg(l.name, ' ') FROM document_labels dl JOIN labels l ON l.id = dl.label_id
              WHERE dl.document_id = p.document_id),
             (SELECT string_agg(g.name, ' ') FROM document_group_items i JOIN document_groups g ON g.id = i.group_id
              WHERE i.document_id = p.document_id),
             (SELECT string_agg(concat_ws(' ', m.name, r.name), ' ') FROM document_parties dp
              JOIN parties m ON m.id = dp.party_id LEFT JOIN parties r ON r.id = m.merged_into
              WHERE dp.document_id = p.document_id AND NOT dp.dismissed)))), LOWER(unaccent(",
    );
    q.push_bind(strip_nul(word).into_owned()).push("))) > 0");
}

impl Database {
    /// Claims up to `limit` pictures to read, new ones first, then those faces were not looked
    /// for in when `faces` can be. Claims of workers that died are taken over, a few times.
    pub async fn claim_photos(&self, limit: i64, faces: bool) -> Result<Vec<PhotoJob>> {
        Ok(sqlx::query_as(
            "WITH gave_up AS (
                 UPDATE photos SET status = 'failed', attempts = $5, updated_at = NOW(),
                        error = 'The server stopped each time it read this picture'
                 WHERE status = 'processing' AND updated_at < NOW() - make_interval(mins => $3) AND attempts >= $4
             ), due AS (
                 SELECT p.document_id, $2 AND COALESCE(s.recognize_faces, TRUE) AND NOT p.faces_read AS wants_faces
                 FROM photos p LEFT JOIN photo_settings s ON s.user_id = p.user_id
                 WHERE (p.status = 'pending'
                        AND (p.attempts = 0 OR p.updated_at < NOW() - make_interval(mins => p.attempts * p.attempts)))
                    OR (p.status = 'processing' AND p.updated_at < NOW() - make_interval(mins => $3)
                        AND p.attempts < $4)
                    OR ($2 AND p.status = 'done' AND p.is_photo AND NOT p.faces_read
                        AND COALESCE(s.recognize_faces, TRUE))
                 ORDER BY p.status = 'done', p.updated_at DESC
                 LIMIT $1 FOR UPDATE OF p SKIP LOCKED
             ), claimed AS (
                 UPDATE photos p SET status = 'processing', attempts = attempts + 1, updated_at = NOW()
                 FROM due WHERE due.document_id = p.document_id
                 RETURNING p.document_id, p.user_id, p.attempts, due.wants_faces,
                           p.kind_locked AND p.is_photo AS said_photo
             )
             SELECT c.*, d.original_filename AS name, d.file_path,
                    COALESCE(LEAST(d.original_created_at, d.original_modified_at), d.created_at, NOW()) AS file_time
             FROM claimed c JOIN documents d ON d.id = c.document_id",
        )
        .bind(limit)
        .bind(faces)
        .bind(CLAIM_EXPIRY_MINUTES)
        .bind(MAX_ATTEMPTS)
        .bind(GAVE_UP)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Has files that could not be read read again.
    pub async fn retry_failed_photos(&self) -> Result<u64> {
        let retried = sqlx::query(
            "UPDATE photos SET status = 'pending', attempts = 0, error = NULL
             WHERE status = 'failed' AND attempts < $1",
        )
        .bind(GAVE_UP)
        .execute(&self.pool)
        .await?;
        Ok(retried.rows_affected())
    }

    /// Stores what a picture turned out to be, leaving alone what the user said about it. False
    /// when the document is gone.
    pub async fn store_photo(&self, job: &PhotoJob, read: &PhotoRead) -> Result<bool> {
        let mut tx = self.pool.begin().await?;
        if read.faces.is_some() {
            // Before the photo's row, as everything that changes faces does.
            super::faces::lock(&mut tx, job.user_id).await?;
        }
        let place = read.place.as_ref();
        let is_photo: Option<bool> = sqlx::query_scalar(
            "UPDATE photos p SET status = 'done', attempts = 0, error = NULL, updated_at = NOW(),
                    width = $2, height = $3, camera = $4, details = $5, looks_like_paper = $6,
                    is_photo = CASE WHEN p.kind_locked THEN p.is_photo
                                    ELSE NOT ($6 OR COALESCE(d.ocr_word_count, 0) >= $7) END,
                    taken_at = CASE WHEN p.taken_from = 'user' THEN p.taken_at ELSE $8 END,
                    taken_from = CASE WHEN p.taken_from = 'user' THEN p.taken_from ELSE $9 END,
                    lat = CASE WHEN p.location_from = 'user' THEN p.lat ELSE $10 END,
                    lon = CASE WHEN p.location_from = 'user' THEN p.lon ELSE $11 END,
                    place = CASE WHEN p.location_from = 'user' THEN p.place ELSE $12 END,
                    region = CASE WHEN p.location_from = 'user' THEN p.region ELSE $13 END,
                    country = CASE WHEN p.location_from = 'user' THEN p.country ELSE $14 END,
                    location_from = CASE WHEN p.location_from = 'user' THEN 'user'
                                         WHEN $10::float8 IS NOT NULL THEN 'exif' END
             FROM documents d WHERE d.id = p.document_id AND p.document_id = $1
             RETURNING p.is_photo",
        )
        .bind(job.document_id)
        .bind(read.width)
        .bind(read.height)
        .bind(read.camera.for_db())
        .bind(read.details.for_db())
        .bind(read.looks_like_paper)
        .bind(PAPER_WORDS)
        .bind(read.taken_at)
        .bind(read.taken_from)
        .bind(read.position.map(|p| p.0))
        .bind(read.position.map(|p| p.1))
        .bind(place.map(|p| p.name.as_str()))
        .bind(place.and_then(|p| p.region.as_deref()))
        .bind(place.map(|p| p.country.as_str()))
        .fetch_optional(&mut *tx)
        .await?;
        if let (Some(true), Some(faces)) = (is_photo, &read.faces) {
            super::faces::add(&mut tx, job.user_id, job.document_id, faces).await?;
        }
        tx.commit().await?;
        Ok(is_photo.is_some())
    }

    /// Records that a picture could not be read, for good after a few tries.
    pub async fn fail_photo(&self, job: &PhotoJob, error: &str) -> Result<()> {
        sqlx::query(
            "UPDATE photos SET status = CASE WHEN attempts >= $3 THEN 'failed' ELSE 'pending' END,
                    error = LEFT($2, 500), updated_at = NOW()
             WHERE document_id = $1",
        )
        .bind(job.document_id)
        .bind(error.for_db())
        .bind(MAX_ATTEMPTS)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Decides again whether a picture is a photo now that its text is known. Before the picture
    /// itself was read, reading it decides. A favourite stays a photo however much is written in
    /// it, as does one whose faces were named (`kind_locked`).
    pub async fn settle_photo_kind(&self, document_id: Uuid) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        let owner: Option<Uuid> =
            sqlx::query_scalar("SELECT user_id FROM photos WHERE document_id = $1")
                .bind(document_id)
                .fetch_optional(&mut *tx)
                .await?;
        let Some(owner) = owner else {
            return Ok(());
        };
        super::faces::lock(&mut tx, owner).await?;
        let changed: Option<(Uuid, bool)> = sqlx::query_as(
            "UPDATE photos p SET is_photo = NOT p.is_photo, updated_at = NOW()
             FROM documents d
             WHERE d.id = p.document_id AND p.document_id = $1 AND NOT p.kind_locked AND p.status = 'done'
               AND p.is_photo = (p.looks_like_paper OR COALESCE(d.ocr_word_count, 0) >= $2)
               AND NOT (p.is_photo AND p.favorite)
             RETURNING p.user_id, p.is_photo",
        )
        .bind(document_id)
        .bind(PAPER_WORDS)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some((user_id, false)) = changed {
            super::faces::forget(&mut tx, user_id, &[document_id]).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Whether a document is a picture nobody takes for a paper: `None` when it is no picture,
    /// or has not been looked at.
    pub async fn is_photo(&self, document_id: Uuid) -> Result<Option<bool>> {
        Ok(sqlx::query_scalar(
            "SELECT is_photo FROM photos WHERE document_id = $1 AND (kind_locked OR status = 'done')",
        )
        .bind(document_id)
        .fetch_optional(&self.pool)
        .await?)
    }

    pub async fn list_photos(
        &self,
        user_id: Uuid,
        filter: &PhotoFilter,
        bounds: Option<Bounds>,
        after: Option<Cursor>,
        limit: i64,
    ) -> Result<Vec<Photo>> {
        let mut q = QueryBuilder::new("SELECT ");
        q.push(PHOTO)
            .push(" FROM photos p JOIN documents d ON d.id = p.document_id");
        push_filter(&mut q, user_id, filter, bounds);
        if let Some((taken_at, id)) = after {
            q.push(" AND (p.taken_at, p.document_id) < (")
                .push_bind(taken_at);
            q.push(", ").push_bind(id).push(")");
        }
        q.push(" ORDER BY p.taken_at DESC, p.document_id DESC LIMIT ")
            .push_bind(limit);
        Ok(q.build_query_as().fetch_all(&self.pool).await?)
    }

    /// Photos per month, newest first.
    pub async fn photo_months(
        &self,
        user_id: Uuid,
        filter: &PhotoFilter,
        bounds: Option<Bounds>,
    ) -> Result<Vec<PhotoMonth>> {
        let mut q = QueryBuilder::new(
            "SELECT EXTRACT(YEAR FROM p.taken_at)::int AS year, EXTRACT(MONTH FROM p.taken_at)::int AS month,
                    COUNT(*) AS count,
                    (array_agg(p.document_id ORDER BY p.favorite DESC, p.status = 'done' DESC, p.taken_at DESC))[1] AS cover_id
             FROM photos p JOIN documents d ON d.id = p.document_id",
        );
        push_filter(&mut q, user_id, filter, bounds);
        q.push(" GROUP BY 1, 2 ORDER BY 1 DESC, 2 DESC");
        Ok(q.build_query_as().fetch_all(&self.pool).await?)
    }

    /// The groups of documents that have photos in them, by name.
    pub async fn photo_albums(&self, user_id: Uuid) -> Result<Vec<PhotoAlbum>> {
        Ok(sqlx::query_as(
            "SELECT g.id, g.name, COUNT(*) AS count,
                    (array_agg(p.document_id ORDER BY p.favorite DESC, p.status = 'done' DESC, p.taken_at DESC))[1] AS cover_id
             FROM document_groups g
             JOIN document_group_items i ON i.group_id = g.id
             JOIN photos p ON p.document_id = i.document_id
             WHERE g.user_id = $1 AND p.user_id = $1 AND p.is_photo
             GROUP BY g.id, g.name ORDER BY lower(g.name), g.id",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Photos on the map, those within a finger's width of each other at this zoom as one.
    pub async fn photo_clusters(
        &self,
        user_id: Uuid,
        filter: &PhotoFilter,
        bounds: Option<Bounds>,
        zoom: u8,
    ) -> Result<Vec<PhotoCluster>> {
        const PIXELS: f64 = 64.0;
        // Degrees of longitude, and of the map's stretched latitude.
        let cell = 360.0 * PIXELS / (256.0 * f64::from(1u32 << zoom.min(22)));
        let mut q = QueryBuilder::new(
            "SELECT AVG(p.lat) AS lat, AVG(p.lon) AS lon, COUNT(*) AS count,
                    (array_agg(p.document_id ORDER BY p.favorite DESC, p.taken_at DESC))[1] AS cover_id,
                    MIN(p.lon) AS west, MIN(p.lat) AS south, MAX(p.lon) AS east, MAX(p.lat) AS north
             FROM photos p JOIN documents d ON d.id = p.document_id",
        );
        push_filter(&mut q, user_id, filter, bounds);
        q.push(" AND p.lat IS NOT NULL GROUP BY FLOOR(p.lon / ")
            .push_bind(cell);
        q.push("), FLOOR(DEGREES(LN(TAN(RADIANS(45 + LEAST(GREATEST(p.lat, -85), 85) / 2)))) / ")
            .push_bind(cell);
        q.push(") ORDER BY count DESC LIMIT 2000");
        Ok(q.build_query_as().fetch_all(&self.pool).await?)
    }

    pub async fn photo(
        &self,
        user_id: Uuid,
        id: Uuid,
    ) -> Result<Option<(Photo, PhotoExtra, Vec<PhotoFace>)>> {
        let sql = format!(
            "SELECT {PHOTO} FROM photos p JOIN documents d ON d.id = p.document_id
             WHERE p.document_id = $1 AND p.user_id = $2"
        );
        let photo: Option<Photo> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(id)
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await?;
        let Some(photo) = photo else {
            return Ok(None);
        };
        let extra = sqlx::query_as(
            "SELECT p.is_photo, p.taken_from, p.location_from, p.country, p.camera, p.details, d.file_size,
                    d.mime_type, x.summary, p.error, p.faces_read
             FROM photos p JOIN documents d ON d.id = p.document_id
             LEFT JOIN document_profiles x ON x.document_id = p.document_id
             WHERE p.document_id = $1",
        )
        .bind(id)
        .fetch_one(&self.pool)
        .await?;
        let faces = self.faces_of_photo(id).await?;
        Ok(Some((photo, extra, faces)))
    }

    /// Where the file of one of the user's pictures is.
    pub async fn photo_file(&self, user_id: Uuid, id: Uuid) -> Result<Option<String>> {
        Ok(sqlx::query_scalar(
            "SELECT d.file_path FROM photos p JOIN documents d ON d.id = p.document_id
             WHERE p.document_id = $1 AND p.user_id = $2",
        )
        .bind(id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?)
    }

    /// Whether the time of one of these photos is still to be read from its file.
    pub async fn time_unknown(&self, user_id: Uuid, ids: &[Uuid]) -> Result<bool> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM photos WHERE user_id = $1 AND document_id = ANY($2)
                            AND status IN ('pending', 'processing') AND taken_from = 'file')",
        )
        .bind(user_id)
        .bind(ids)
        .fetch_one(&self.pool)
        .await?)
    }

    /// Changes the user's photos among `change.ids`; returns how many there are.
    pub async fn change_photos(
        &self,
        user_id: Uuid,
        change: &ChangePhotos,
        place: Option<&Place>,
    ) -> Result<u64> {
        let mut tx = self.pool.begin().await?;
        if change.is_photo.is_some() {
            super::faces::lock(&mut tx, user_id).await?;
        }
        let remove = change.remove_position.unwrap_or_default();
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "UPDATE photos SET
                 favorite = COALESCE($3, favorite),
                 taken_at = COALESCE($4, taken_at) + make_interval(mins => COALESCE($5, 0)),
                 taken_from = CASE WHEN $4 IS NOT NULL OR $5 IS NOT NULL THEN 'user' ELSE taken_from END,
                 lat = CASE WHEN $6 OR $7::float8 IS NOT NULL THEN $7 ELSE lat END,
                 lon = CASE WHEN $6 OR $7::float8 IS NOT NULL THEN $8 ELSE lon END,
                 place = CASE WHEN $6 OR $7::float8 IS NOT NULL THEN $9 ELSE place END,
                 region = CASE WHEN $6 OR $7::float8 IS NOT NULL THEN $10 ELSE region END,
                 country = CASE WHEN $6 OR $7::float8 IS NOT NULL THEN $11 ELSE country END,
                 location_from = CASE WHEN $6 OR $7::float8 IS NOT NULL THEN 'user' ELSE location_from END,
                 updated_at = NOW()
             WHERE user_id = $1 AND document_id = ANY($2)
             RETURNING document_id",
        )
        .bind(user_id)
        .bind(&change.ids)
        .bind(change.favorite)
        .bind(change.taken_at)
        .bind(change.shift_minutes)
        .bind(remove)
        .bind(change.position.filter(|_| !remove).map(|p| p.lat))
        .bind(change.position.filter(|_| !remove).map(|p| p.lon))
        .bind(place.map(|p| p.name.as_str()))
        .bind(place.and_then(|p| p.region.as_deref()))
        .bind(place.map(|p| p.country.as_str()))
        .fetch_all(&mut *tx)
        .await?;
        if let Some(is_photo) = change.is_photo {
            set_kind(&mut tx, user_id, &ids, is_photo).await?;
        }
        if change.reset.unwrap_or_default() {
            sqlx::query(
                "UPDATE photos SET status = 'pending', attempts = 0, taken_from = 'file', location_from = NULL
                 WHERE document_id = ANY($1)",
            )
            .bind(&ids)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(ids.len() as u64)
    }

    pub async fn photo_status(&self, user_id: Uuid, faces_installed: bool) -> Result<PhotoStatus> {
        #[derive(FromRow)]
        struct Row {
            photos: i64,
            papers: i64,
            located: i64,
            favorites: i64,
            waiting: i64,
            failed: i64,
            faces_waiting: i64,
            faces: i64,
            faces_enabled: bool,
        }
        let row: Row = sqlx::query_as(
            "SELECT COUNT(*) FILTER (WHERE is_photo) AS photos, COUNT(*) FILTER (WHERE NOT is_photo) AS papers,
                    COUNT(*) FILTER (WHERE is_photo AND lat IS NOT NULL) AS located,
                    COUNT(*) FILTER (WHERE is_photo AND favorite) AS favorites,
                    COUNT(*) FILTER (WHERE status IN ('pending', 'processing')) AS waiting,
                    COUNT(*) FILTER (WHERE status = 'failed') AS failed,
                    COUNT(*) FILTER (WHERE is_photo AND status <> 'failed' AND NOT faces_read) AS faces_waiting,
                    (SELECT COUNT(*) FROM faces WHERE user_id = $1) AS faces,
                    COALESCE((SELECT recognize_faces FROM photo_settings WHERE user_id = $1), TRUE) AS faces_enabled
             FROM photos WHERE user_id = $1",
        )
        .bind(user_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(PhotoStatus {
            photos: row.photos,
            papers: row.papers,
            located: row.located,
            favorites: row.favorites,
            waiting: row.waiting,
            failed: row.failed,
            faces_waiting: row.faces_waiting,
            faces: row.faces,
            faces_installed,
            faces_enabled: row.faces_enabled,
        })
    }
}

async fn set_kind(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    ids: &[Uuid],
    is_photo: bool,
) -> Result<()> {
    sqlx::query("UPDATE photos SET is_photo = $2, kind_locked = TRUE WHERE document_id = ANY($1)")
        .bind(ids)
        .bind(is_photo)
        .execute(&mut **tx)
        .await?;
    if !is_photo {
        super::faces::forget(tx, user_id, ids).await?;
    }
    Ok(())
}
