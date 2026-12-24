//! Faces and the people they are. Every query is scoped to the owner.
//!
//! Who is in a photo is also kept as links between documents and records (origin 'face'), so a
//! person's page and every filter by person see it; `link` rewrites those after each change.

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use sqlx::{FromRow, Postgres, Transaction};
use uuid::Uuid;

use super::Database;
use crate::models::parties::PartyRef;
use crate::models::photos::{FaceGroup, FaceGroupQuery, GroupedFace, PhotoFace};
use crate::parties::catalogue::PartyKind;
use crate::photos::faces::groups::{self, Apart, Group};
use crate::photos::faces::{Embedding, Face};

/// The role a person has in a photo of them.
pub const PICTURED: &str = "pictured";

/// Groups as they are shown. Groups of one person, by record, count as one under the largest;
/// `whom` is that record, or the group itself while nobody is named.
const GROUPS: &str = "
    WITH counted AS (
        SELECT g.id, g.hidden, COALESCE(p.merged_into, p.id) AS party_id,
               COALESCE(p.merged_into, p.id, g.id) AS whom, f.document_id, f.id AS face_id, f.confirmed,
               f.score * LEAST(f.w * f.h * 40, 1) AS quality, a.favorite
        FROM faces f JOIN face_groups g ON g.id = f.group_id JOIN photos a ON a.document_id = f.document_id
        LEFT JOIN parties p ON p.id = g.party_id
        WHERE f.user_id = $1
    ), shown AS (
        SELECT (array_agg(id ORDER BY size DESC, id))[1] AS id, whom, party_id, bool_and(hidden) AS hidden
        FROM (SELECT id, whom, party_id, hidden, COUNT(*) AS size FROM counted
              GROUP BY id, whom, party_id, hidden) g
        GROUP BY whom, party_id
    ), listed AS (
        SELECT s.id, s.whom, s.hidden, r.id AS person_id, r.name AS person_name, r.norm AS person_norm,
               COUNT(DISTINCT c.document_id) AS photo_count,
               (array_agg(c.face_id ORDER BY c.quality DESC, c.face_id))[1] AS cover_face_id
        FROM shown s JOIN counted c ON c.whom = s.whom
        LEFT JOIN parties r ON r.id = s.party_id
        GROUP BY s.id, s.whom, s.hidden, r.id, r.name, r.norm
    ) ";

#[derive(FromRow)]
struct GroupRow {
    id: Uuid,
    hidden: bool,
    person_id: Option<Uuid>,
    person_name: Option<String>,
    photo_count: i64,
    cover_face_id: Uuid,
}

fn person(id: Option<Uuid>, name: Option<String>) -> Option<PartyRef> {
    Some(PartyRef {
        id: id?,
        kind: PartyKind::Person,
        name: name?,
    })
}

impl From<GroupRow> for FaceGroup {
    fn from(row: GroupRow) -> Self {
        Self {
            id: row.id,
            person: person(row.person_id, row.person_name),
            hidden: row.hidden,
            photo_count: row.photo_count,
            cover_face_id: row.cover_face_id,
        }
    }
}

/// One change of a user's groups at a time. Taken before the rows of photos are changed.
pub(super) async fn lock(tx: &mut Transaction<'_, Postgres>, user_id: Uuid) -> Result<()> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('faces:' || $1::text, 0))")
        .bind(user_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Every group of the user's with its faces, and what is known about pairs of them.
struct Known {
    groups: Vec<Group>,
    hidden: HashSet<Uuid>,
    /// Told apart by the user.
    apart: Apart,
    /// Seen in one photo.
    together: Apart,
}

async fn known(tx: &mut Transaction<'_, Postgres>, user_id: Uuid) -> Result<Known> {
    #[derive(FromRow)]
    struct Row {
        group_id: Uuid,
        document_id: Uuid,
        named: bool,
        hidden: bool,
        embedding: Vec<u8>,
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT f.group_id, f.document_id, g.party_id IS NOT NULL AS named, g.hidden, f.embedding
         FROM faces f JOIN face_groups g ON g.id = f.group_id WHERE f.user_id = $1",
    )
    .bind(user_id)
    .fetch_all(&mut **tx)
    .await?;
    let together = groups::seen_together(rows.iter().map(|r| (r.document_id, r.group_id)));
    let hidden = rows
        .iter()
        .filter(|r| r.hidden)
        .map(|r| r.group_id)
        .collect();
    let mut by_id: HashMap<Uuid, Group> = HashMap::new();
    for row in rows {
        let group = by_id.entry(row.group_id).or_insert_with(|| Group {
            id: row.group_id,
            named: row.named,
            faces: Vec::new(),
        });
        group.faces.extend(Embedding::from_bytes(&row.embedding));
    }
    let apart: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT a.low_id, a.high_id FROM face_groups_apart a JOIN face_groups g ON g.id = a.low_id
         WHERE g.user_id = $1",
    )
    .bind(user_id)
    .fetch_all(&mut **tx)
    .await?;
    let mut groups: Vec<Group> = by_id.into_values().collect();
    groups.retain(|g| !g.faces.is_empty());
    groups.sort_by_key(|g| g.id);
    Ok(Known {
        groups,
        hidden,
        apart: apart.into_iter().collect(),
        together,
    })
}

async fn new_group(tx: &mut Transaction<'_, Postgres>, user_id: Uuid) -> Result<Uuid> {
    Ok(
        sqlx::query_scalar("INSERT INTO face_groups (user_id) VALUES ($1) RETURNING id")
            .bind(user_id)
            .fetch_one(&mut **tx)
            .await?,
    )
}

/// Stores the faces found in a photo, each in the group it belongs to. Not when they were stored
/// already, or the user has turned this off since the photo was opened.
pub(super) async fn add(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    document_id: Uuid,
    faces: &[Face],
) -> Result<()> {
    lock(tx, user_id).await?;
    let wanted: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM photos p LEFT JOIN photo_settings s ON s.user_id = p.user_id
                        WHERE p.document_id = $1 AND NOT p.faces_read AND COALESCE(s.recognize_faces, TRUE))",
    )
    .bind(document_id)
    .fetch_one(&mut **tx)
    .await?;
    if !wanted {
        return Ok(());
    }
    sqlx::query("DELETE FROM faces WHERE document_id = $1")
        .bind(document_id)
        .execute(&mut **tx)
        .await?;
    sqlx::query("UPDATE photos SET faces_read = TRUE WHERE document_id = $1")
        .bind(document_id)
        .execute(&mut **tx)
        .await?;
    let mut known = known(tx, user_id).await?;
    let mut taken: HashSet<Uuid> = HashSet::new();
    for face in faces {
        let home = groups::home(&face.embedding, &known.groups, &taken);
        let group = match home {
            Some(group) => group,
            None => new_group(tx, user_id).await?,
        };
        insert(tx, user_id, document_id, group, face).await?;
        taken.insert(group);
        match known.groups.iter_mut().find(|g| g.id == group) {
            Some(g) => g.faces.push(face.embedding.clone()),
            None => known.groups.push(Group {
                id: group,
                named: false,
                faces: vec![face.embedding.clone()],
            }),
        }
    }
    for &a in &taken {
        known
            .together
            .extend(taken.iter().filter(|b| a < **b).map(|b| (a, *b)));
    }
    for group in taken {
        if let Some((kept, gone)) =
            groups::joined(group, &known.groups, &known.apart, &known.together)
        {
            merge(tx, kept, gone, Merge::Likeness).await?;
            // The next one is compared with what is true now.
            known = self::known(tx, user_id).await?;
        }
    }
    tidy(tx, user_id).await?;
    link(tx, user_id, &[document_id]).await
}

async fn insert(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    document_id: Uuid,
    group_id: Uuid,
    face: &Face,
) -> Result<()> {
    let [x, y, w, h] = face.area;
    sqlx::query(
        "INSERT INTO faces (user_id, document_id, group_id, x, y, w, h, score, embedding)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(user_id)
    .bind(document_id)
    .bind(group_id)
    .bind(x)
    .bind(y)
    .bind(w)
    .bind(h)
    .bind(face.score)
    .bind(face.embedding.to_bytes())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Who says that two groups are one person.
#[derive(Clone, Copy, PartialEq)]
enum Merge {
    User,
    /// Nobody: they look alike. A person who is hidden stays hidden.
    Likeness,
}

/// Moves everything of `gone` to `kept`, which takes its name when it has none.
async fn merge(
    tx: &mut Transaction<'_, Postgres>,
    kept: Uuid,
    gone: Uuid,
    why: Merge,
) -> Result<()> {
    let documents: Vec<Uuid> = sqlx::query_scalar(
        "UPDATE faces SET group_id = $1 WHERE group_id = $2 RETURNING document_id",
    )
    .bind(kept)
    .bind(gone)
    .fetch_all(&mut **tx)
    .await?;
    sqlx::query(
        "INSERT INTO face_groups_apart (low_id, high_id)
         SELECT LEAST($1, o.id), GREATEST($1, o.id)
         FROM (SELECT CASE WHEN low_id = $2 THEN high_id ELSE low_id END AS id FROM face_groups_apart
               WHERE $2 IN (low_id, high_id)) o
         WHERE o.id <> $1 ON CONFLICT DO NOTHING",
    )
    .bind(kept)
    .bind(gone)
    .execute(&mut **tx)
    .await?;
    super::trash::move_trashed_faces(tx, kept, gone).await?;
    let user_id: Uuid = sqlx::query_scalar(
        "WITH gone AS (DELETE FROM face_groups WHERE id = $2 RETURNING party_id, hidden)
         UPDATE face_groups g SET party_id = COALESCE(g.party_id, gone.party_id),
                hidden = CASE WHEN NOT $3 THEN g.hidden AND gone.hidden
                              WHEN g.party_id IS NOT NULL THEN g.hidden
                              WHEN gone.party_id IS NOT NULL THEN gone.hidden
                              ELSE g.hidden OR gone.hidden END
         FROM gone WHERE g.id = $1 RETURNING g.user_id",
    )
    .bind(kept)
    .bind(gone)
    .bind(why == Merge::Likeness)
    .fetch_one(&mut **tx)
    .await?;
    // The kept group may only now have a name, so its other photos change too.
    let all: Vec<Uuid> =
        sqlx::query_scalar("SELECT DISTINCT document_id FROM faces WHERE group_id = $1")
            .bind(kept)
            .fetch_all(&mut **tx)
            .await?;
    let documents: Vec<Uuid> = documents.into_iter().chain(all).collect();
    link(tx, user_id, &documents).await
}

/// Removes groups without faces, in the library or in the trash.
async fn tidy(tx: &mut Transaction<'_, Postgres>, user_id: Uuid) -> Result<()> {
    sqlx::query(
        "DELETE FROM face_groups g WHERE g.user_id = $1
           AND NOT EXISTS (SELECT 1 FROM faces f WHERE f.group_id = g.id)
           AND NOT EXISTS (SELECT 1 FROM trashed_rows t
                           WHERE t.table_name = 'faces' AND t.data->>'group_id' = g.id::text)",
    )
    .bind(user_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Forgets the faces of these photos.
pub(super) async fn forget(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    documents: &[Uuid],
) -> Result<()> {
    lock(tx, user_id).await?;
    sqlx::query("DELETE FROM faces WHERE user_id = $1 AND document_id = ANY($2)")
        .bind(user_id)
        .bind(documents)
        .execute(&mut **tx)
        .await?;
    sqlx::query(
        "UPDATE photos SET faces_read = FALSE WHERE user_id = $1 AND document_id = ANY($2)",
    )
    .bind(user_id)
    .bind(documents)
    .execute(&mut **tx)
    .await?;
    tidy(tx, user_id).await?;
    link(tx, user_id, documents).await
}

/// Makes the photos of these records say again who is in them, after records were taken apart.
pub(super) async fn relink(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    parties: &[Uuid],
) -> Result<()> {
    lock(tx, user_id).await?;
    let documents: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT f.document_id FROM faces f JOIN face_groups g ON g.id = f.group_id
         JOIN parties p ON p.id = g.party_id
         WHERE f.user_id = $1 AND COALESCE(p.merged_into, p.id) = ANY($2)",
    )
    .bind(user_id)
    .bind(parties)
    .fetch_all(&mut **tx)
    .await?;
    link(tx, user_id, &documents).await
}

/// Makes the links of these photos say who is in them. What the user linked, or removed, stays.
pub(super) async fn link(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    documents: &[Uuid],
) -> Result<()> {
    sqlx::query(
        "DELETE FROM document_parties WHERE user_id = $1 AND document_id = ANY($2) AND origin = 'face'",
    )
    .bind(user_id)
    .bind(documents)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "INSERT INTO document_parties (document_id, party_id, user_id, roles, origin)
         SELECT DISTINCT f.document_id, COALESCE(p.merged_into, p.id), $1, ARRAY[$3], 'face'
         FROM faces f JOIN face_groups g ON g.id = f.group_id JOIN parties p ON p.id = g.party_id
         WHERE f.user_id = $1 AND f.document_id = ANY($2)
           AND NOT EXISTS (
               SELECT 1 FROM document_parties x JOIN parties m ON m.id = x.party_id
               WHERE x.document_id = f.document_id AND x.dismissed
                 AND COALESCE(m.merged_into, m.id) = COALESCE(p.merged_into, p.id))
         ON CONFLICT (document_id, party_id) DO NOTHING",
    )
    .bind(user_id)
    .bind(documents)
    .bind(PICTURED)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn photos_of(tx: &mut Transaction<'_, Postgres>, group_id: Uuid) -> Result<Vec<Uuid>> {
    Ok(
        sqlx::query_scalar("SELECT DISTINCT document_id FROM faces WHERE group_id = $1")
            .bind(group_id)
            .fetch_all(&mut **tx)
            .await?,
    )
}

/// Pictures whose faces the user names are photos, however much text is read from them later.
async fn keep_as_photos(tx: &mut Transaction<'_, Postgres>, documents: &[Uuid]) -> Result<()> {
    sqlx::query("UPDATE photos SET kind_locked = TRUE WHERE document_id = ANY($1) AND is_photo")
        .bind(documents)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// The group and the others shown as one person with it: those of the same record, or of records
/// merged with it.
async fn same_person(tx: &mut Transaction<'_, Postgres>, group_id: Uuid) -> Result<Vec<Uuid>> {
    Ok(sqlx::query_scalar(
        "SELECT g.id FROM face_groups g LEFT JOIN parties p ON p.id = g.party_id
         WHERE g.id = $1 OR COALESCE(p.merged_into, p.id) = (
             SELECT COALESCE(q.merged_into, q.id) FROM face_groups own JOIN parties q ON q.id = own.party_id
             WHERE own.id = $1)",
    )
    .bind(group_id)
    .fetch_all(&mut **tx)
    .await?)
}

/// The group that is this record's, when there is one.
async fn group_of_party(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    party_id: Uuid,
    besides: Option<Uuid>,
) -> Result<Option<Uuid>> {
    Ok(sqlx::query_scalar(
        "SELECT g.id FROM face_groups g JOIN parties p ON p.id = g.party_id
         WHERE g.user_id = $1 AND COALESCE(p.merged_into, p.id) = $2 AND g.id IS DISTINCT FROM $3
         ORDER BY (SELECT COUNT(*) FROM faces f WHERE f.group_id = g.id) DESC LIMIT 1",
    )
    .bind(user_id)
    .bind(party_id)
    .bind(besides)
    .fetch_optional(&mut **tx)
    .await?)
}

async fn owns(tx: &mut Transaction<'_, Postgres>, user_id: Uuid, group_id: Uuid) -> Result<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM face_groups g JOIN faces f ON f.group_id = g.id
                        WHERE g.id = $1 AND g.user_id = $2)",
    )
    .bind(group_id)
    .bind(user_id)
    .fetch_one(&mut **tx)
    .await?)
}

/// Where moved faces go.
#[derive(Debug, Clone, Copy)]
pub enum Destination {
    Group(Uuid),
    Party(Uuid),
    /// Somebody else: a group of their own.
    Unknown,
}

impl Database {
    pub(super) async fn faces_of_photo(&self, document_id: Uuid) -> Result<Vec<PhotoFace>> {
        #[derive(FromRow)]
        struct Row {
            id: Uuid,
            group_id: Uuid,
            x: f32,
            y: f32,
            w: f32,
            h: f32,
            person_id: Option<Uuid>,
            person_name: Option<String>,
        }
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT f.id, f.group_id, f.x, f.y, f.w, f.h, r.id AS person_id, r.name AS person_name
             FROM faces f JOIN face_groups g ON g.id = f.group_id
             LEFT JOIN parties p ON p.id = g.party_id
             LEFT JOIN parties r ON r.id = COALESCE(p.merged_into, p.id)
             WHERE f.document_id = $1 ORDER BY f.x + f.w / 2, f.id",
        )
        .bind(document_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| PhotoFace {
                id: r.id,
                group_id: r.group_id,
                area: [r.x, r.y, r.w, r.h],
                person: person(r.person_id, r.person_name),
            })
            .collect())
    }

    /// People first, by name; then the unnamed, most photos first.
    pub async fn list_face_groups(
        &self,
        user_id: Uuid,
        query: &FaceGroupQuery,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<FaceGroup>, i64)> {
        const MATCHING: &str =
            "FROM listed WHERE hidden = $2 AND ($3::bool IS NULL OR (person_id IS NOT NULL) = $3)
             AND (person_id IS NOT NULL OR photo_count >= $4)";
        let sql = format!(
            "{GROUPS} SELECT * {MATCHING}
             ORDER BY person_id IS NULL, substring(person_norm FROM '[^ ]+$'), person_norm, photo_count DESC, id
             LIMIT $5 OFFSET $6"
        );
        let least = query.min_photos.unwrap_or(1);
        let rows: Vec<GroupRow> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(user_id)
            .bind(query.hidden)
            .bind(query.named)
            .bind(least)
            .bind(limit)
            .bind(offset)
            .fetch_all(&self.pool)
            .await?;
        let count = format!("{GROUPS} SELECT COUNT(*) {MATCHING}");
        let total = sqlx::query_scalar(sqlx::AssertSqlSafe(count))
            .bind(user_id)
            .bind(query.hidden)
            .bind(query.named)
            .bind(least)
            .fetch_one(&self.pool)
            .await?;
        Ok((rows.into_iter().map(Into::into).collect(), total))
    }

    /// The groups with these ids, each as it is shown (see `GROUPS`).
    pub async fn face_groups(&self, user_id: Uuid, ids: &[Uuid]) -> Result<Vec<FaceGroup>> {
        let sql = format!(
            "{GROUPS} SELECT * FROM listed WHERE whom IN (SELECT whom FROM counted WHERE id = ANY($2))"
        );
        let rows: Vec<GroupRow> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(user_id)
            .bind(ids)
            .fetch_all(&self.pool)
            .await?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    /// The faces of a group, newest photo first.
    pub async fn faces_of_group(
        &self,
        user_id: Uuid,
        group_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<GroupedFace>> {
        Ok(sqlx::query_as(
            "SELECT f.id, f.document_id AS photo_id, a.taken_at, f.confirmed
             FROM faces f JOIN photos a ON a.document_id = f.document_id
             WHERE f.user_id = $1 AND f.group_id IN (
                 SELECT g.id FROM face_groups g LEFT JOIN parties p ON p.id = g.party_id
                 WHERE g.id = $2 OR COALESCE(p.merged_into, p.id) = (
                     SELECT COALESCE(q.merged_into, q.id) FROM face_groups own JOIN parties q ON q.id = own.party_id
                     WHERE own.id = $2))
             ORDER BY a.taken_at DESC, f.id LIMIT $3 OFFSET $4",
        )
        .bind(user_id)
        .bind(group_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Says whose faces a group's are, or with `None` that nobody knows. A record's other group
    /// becomes part of this one. False when there is no such group.
    pub async fn name_face_group(
        &self,
        user_id: Uuid,
        group_id: Uuid,
        party_id: Option<Uuid>,
    ) -> Result<bool> {
        let mut tx = self.pool.begin().await?;
        lock(&mut tx, user_id).await?;
        if !owns(&mut tx, user_id, group_id).await? {
            return Ok(false);
        }
        for other in same_person(&mut tx, group_id).await? {
            if other != group_id {
                merge(&mut tx, group_id, other, Merge::User).await?;
            }
        }
        sqlx::query(
            "UPDATE face_groups SET party_id = $2, hidden = hidden AND $2::uuid IS NULL WHERE id = $1",
        )
        .bind(group_id)
        .bind(party_id)
        .execute(&mut *tx)
        .await?;
        if let Some(party) = party_id {
            while let Some(other) = group_of_party(&mut tx, user_id, party, Some(group_id)).await? {
                merge(&mut tx, group_id, other, Merge::User).await?;
            }
        }
        let documents = photos_of(&mut tx, group_id).await?;
        if party_id.is_some() {
            keep_as_photos(&mut tx, &documents).await?;
        }
        link(&mut tx, user_id, &documents).await?;
        tx.commit().await?;
        Ok(true)
    }

    pub async fn hide_face_group(
        &self,
        user_id: Uuid,
        group_id: Uuid,
        hidden: bool,
    ) -> Result<bool> {
        let mut tx = self.pool.begin().await?;
        lock(&mut tx, user_id).await?;
        if !owns(&mut tx, user_id, group_id).await? {
            return Ok(false);
        }
        let groups = same_person(&mut tx, group_id).await?;
        sqlx::query("UPDATE face_groups SET hidden = $2 WHERE id = ANY($1)")
            .bind(groups)
            .bind(hidden)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(true)
    }

    /// Makes two groups one: they are the same person. False when one is not the user's.
    pub async fn merge_face_groups(&self, user_id: Uuid, kept: Uuid, gone: Uuid) -> Result<bool> {
        let mut tx = self.pool.begin().await?;
        lock(&mut tx, user_id).await?;
        if kept == gone
            || !owns(&mut tx, user_id, kept).await?
            || !owns(&mut tx, user_id, gone).await?
        {
            return Ok(false);
        }
        for other in same_person(&mut tx, gone).await? {
            if other != kept {
                merge(&mut tx, kept, other, Merge::User).await?;
            }
        }
        tx.commit().await?;
        Ok(true)
    }

    /// Remembers that two groups are different people.
    pub async fn set_face_groups_apart(&self, user_id: Uuid, a: Uuid, b: Uuid) -> Result<bool> {
        let mut tx = self.pool.begin().await?;
        lock(&mut tx, user_id).await?;
        if a == b || !owns(&mut tx, user_id, a).await? || !owns(&mut tx, user_id, b).await? {
            return Ok(false);
        }
        set_apart(&mut tx, a, b).await?;
        tx.commit().await?;
        Ok(true)
    }

    /// Moves faces the user found in the wrong place. Returns how many there were, or `None`
    /// when the destination is not the user's.
    pub async fn move_faces(
        &self,
        user_id: Uuid,
        faces: &[Uuid],
        to: Destination,
    ) -> Result<Option<u64>> {
        let mut tx = self.pool.begin().await?;
        lock(&mut tx, user_id).await?;
        let target = match to {
            Destination::Group(group) if !owns(&mut tx, user_id, group).await? => return Ok(None),
            Destination::Group(group) => group,
            Destination::Party(party) => {
                match group_of_party(&mut tx, user_id, party, None).await? {
                    Some(group) => group,
                    None => {
                        let group = new_group(&mut tx, user_id).await?;
                        sqlx::query("UPDATE face_groups SET party_id = $2 WHERE id = $1")
                            .bind(group)
                            .bind(party)
                            .execute(&mut *tx)
                            .await?;
                        group
                    }
                }
            }
            Destination::Unknown => new_group(&mut tx, user_id).await?,
        };
        let moved: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "UPDATE faces f SET group_id = $3, confirmed = TRUE FROM faces old
             WHERE old.id = f.id AND f.user_id = $1 AND f.id = ANY($2)
             RETURNING f.document_id, old.group_id",
        )
        .bind(user_id)
        .bind(faces)
        .bind(target)
        .fetch_all(&mut *tx)
        .await?;
        let left: HashSet<Uuid> = moved.iter().map(|(_, group)| *group).collect();
        for group in left {
            // Also when nothing is left there: it is the person the group stands for that the
            // faces are not.
            if group != target {
                set_apart(&mut tx, group, target).await?;
            }
        }
        tidy(&mut tx, user_id).await?;
        let documents: Vec<Uuid> = moved.iter().map(|(document, _)| *document).collect();
        keep_as_photos(&mut tx, &documents).await?;
        link(&mut tx, user_id, &documents).await?;
        tx.commit().await?;
        Ok(Some(moved.len() as u64))
    }

    /// Pairs of groups that may be one person, likeliest first.
    pub async fn face_questions(&self, user_id: Uuid, limit: usize) -> Result<Vec<(Uuid, Uuid)>> {
        let mut tx = self.pool.begin().await?;
        let mut known = known(&mut tx, user_id).await?;
        known.groups.retain(|g| !known.hidden.contains(&g.id));
        Ok(tokio::task::spawn_blocking(move || {
            groups::questions(&known.groups, &known.apart, &known.together, limit)
        })
        .await?)
    }

    /// The photo a face is in, with its file, and where it is in it.
    pub async fn face(&self, user_id: Uuid, id: Uuid) -> Result<Option<(Uuid, String, [f32; 4])>> {
        let row: Option<(Uuid, String, f32, f32, f32, f32)> = sqlx::query_as(
            "SELECT f.document_id, d.file_path, f.x, f.y, f.w, f.h
             FROM faces f JOIN documents d ON d.id = f.document_id WHERE f.id = $1 AND f.user_id = $2",
        )
        .bind(id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|(document, path, x, y, w, h)| (document, path, [x, y, w, h])))
    }

    /// Turns looking for faces on or off. What was found stays until it is deleted.
    pub async fn set_face_recognition(&self, user_id: Uuid, enabled: bool) -> Result<()> {
        sqlx::query(
            "INSERT INTO photo_settings (user_id, recognize_faces) VALUES ($1, $2)
             ON CONFLICT (user_id) DO UPDATE SET recognize_faces = EXCLUDED.recognize_faces",
        )
        .bind(user_id)
        .bind(enabled)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Deletes everything that was read from faces, and stops looking for them.
    pub async fn delete_faces(&self, user_id: Uuid) -> Result<u64> {
        self.set_face_recognition(user_id, false).await?;
        let mut tx = self.pool.begin().await?;
        // A photo being stored right now is finished first, and its faces go too.
        lock(&mut tx, user_id).await?;
        let documents: Vec<Uuid> =
            sqlx::query_scalar("SELECT document_id FROM photos WHERE user_id = $1 AND faces_read")
                .bind(user_id)
                .fetch_all(&mut *tx)
                .await?;
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM faces WHERE user_id = $1")
            .bind(user_id)
            .fetch_one(&mut *tx)
            .await?;
        super::trash::forget_trashed_faces(&mut tx, user_id).await?;
        forget(&mut tx, user_id, &documents).await?;
        tx.commit().await?;
        Ok(count as u64)
    }
}

async fn set_apart(tx: &mut Transaction<'_, Postgres>, a: Uuid, b: Uuid) -> Result<()> {
    let (low, high) = groups::pair(a, b);
    sqlx::query(
        "INSERT INTO face_groups_apart (low_id, high_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(low)
    .bind(high)
    .execute(&mut **tx)
    .await?;
    Ok(())
}
