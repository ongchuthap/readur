//! Loads who is linked with whom.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
use chrono::{Local, NaiveDate};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use super::super::Database;
use super::decisions::rules_trusted;
use crate::linking::graph::{
    each_once, Graph, Id, Node, Paper, Relation, Session, Standing, SIGNED, SOLD,
};
use crate::linking::stats::Trust;
use crate::parties::catalogue::{catalogue, FieldShape, PartyKind};

/// Users whose graph is kept in memory.
const MAX_KEPT: usize = 8;

/// A graph and the state of the archive it was made from. Whoever makes one holds the lock, so
/// that requests at the same time wait for it and do not each make their own.
type Kept = Arc<tokio::sync::Mutex<Option<Made>>>;
static KEPT: LazyLock<Mutex<HashMap<Uuid, Kept>>> = LazyLock::new(Mutex::default);

/// A graph nobody looked at for this long is not kept up to date.
const FORGOTTEN: Duration = Duration::from_secs(30 * 60);

struct Made {
    /// Where [`STATE`] was; none when changes were under way that may be missing from the graph.
    state: Option<i64>,
    asked: Instant,
    graph: Arc<Graph>,
}

/// Moves on with every change to what the graph is made of, when it is made and not yet saved.
const STATE: &str = "SELECT last_value + is_called::int FROM linking_changes";
/// Whether every change that moved [`STATE`] on is saved. The writers hold this lock until then.
const ALL_SAVED: &str = "SELECT pg_try_advisory_xact_lock(hashtextextended('linking_changes', 0))";

fn kept(user_id: Uuid) -> Kept {
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if kept.len() >= MAX_KEPT && !kept.contains_key(&user_id) {
        kept.clear();
    }
    kept.entry(user_id).or_default().clone()
}

/// Photos further apart than this are of two occasions.
const SESSION_HOURS: i32 = 6;

/// Every record a paper of the user's names: `(document_id, party, role, printed)`, tentative ones
/// included.
pub(super) const MEMBERS_OF_PAPERS: &str = "
    SELECT l.document_id, COALESCE(p.merged_into, p.id) AS party, l.roles::text[] AS roles
    FROM document_parties l JOIN parties p ON p.id = l.party_id
    WHERE l.user_id = $1 AND NOT l.dismissed
    UNION ALL
    SELECT e.document_id, e.party_id, array_remove(ARRAY[e.role::text], NULL)
    FROM document_entities e JOIN parties p ON p.id = e.party_id
    WHERE e.user_id = $1 AND p.tentative";

/// Fields of the catalogue that name another record.
pub(in crate::db) fn relation_fields() -> Vec<&'static str> {
    let fields = catalogue().fields.iter();
    fields
        .filter(|f| f.shape == FieldShape::Relation)
        .map(|f| f.key.as_str())
        .collect()
}

impl Database {
    /// Everything the diagrams of a user are drawn from. It is made again when something changed.
    pub async fn load_network(&self, user_id: Uuid) -> Result<Arc<Graph>> {
        let kept = kept(user_id);
        let mut kept = kept.lock().await;
        self.renew_network(user_id, &mut kept, Instant::now()).await
    }

    /// Makes the graphs again that changed since somebody looked at them, so that the next look
    /// need not wait for it.
    pub async fn renew_networks(&self) -> Result<()> {
        let all: Vec<(Uuid, Kept)> = {
            let kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
            kept.iter().map(|(user, k)| (*user, k.clone())).collect()
        };
        for (user_id, kept) in all {
            let mut kept = kept.lock().await;
            let asked = kept.as_ref().map(|made| made.asked);
            if let Some(asked) = asked.filter(|at| at.elapsed() < FORGOTTEN) {
                self.renew_network(user_id, &mut kept, asked).await?;
            }
        }
        Ok(())
    }

    async fn renew_network(
        &self,
        user_id: Uuid,
        kept: &mut Option<Made>,
        asked: Instant,
    ) -> Result<Arc<Graph>> {
        let state: i64 = sqlx::query_scalar(STATE).fetch_one(&self.pool).await?;
        let today = Local::now().date_naive();
        if let Some(made) = kept {
            if made.state == Some(state) && made.graph.today == today {
                made.asked = asked;
                return Ok(made.graph.clone());
            }
        }
        // Taken before the graph is read: a change made meanwhile moves on from it.
        let mut tx = self.pool.begin().await?;
        let all_saved: bool = sqlx::query_scalar(ALL_SAVED).fetch_one(&mut *tx).await?;
        let state: i64 = sqlx::query_scalar(STATE).fetch_one(&mut *tx).await?;
        tx.commit().await?;
        let mut connection = self.pool.acquire().await?;
        let graph = Arc::new(make_network(&mut connection, user_id, today).await?);
        *kept = Some(Made {
            state: all_saved.then_some(state),
            asked,
            graph: graph.clone(),
        });
        Ok(graph)
    }
}

async fn make_network(
    connection: &mut PgConnection,
    user_id: Uuid,
    today: NaiveDate,
) -> Result<Graph> {
    let trust = rules_trusted(connection, user_id).await?;
    let (nodes, index) = network_nodes(connection, user_id).await?;
    let papers = network_papers(connection, user_id).await?;
    let sessions = network_sessions(connection, user_id).await?;
    let stated = network_relations(connection, user_id).await?;
    let sides = network_sides(connection, user_id).await?;
    let known = |parties: Vec<Uuid>| -> Vec<Id> {
        parties
            .iter()
            .filter_map(|p| index.get(p).copied())
            .collect()
    };
    let papers = papers.into_iter().map(|p| Paper {
        id: p.document_id,
        day: p.day,
        added: p.added,
        number: p.paper_number,
        parties: known(p.parties),
    });
    let sessions = sessions.into_iter().map(|(day, parties)| Session {
        day: Some(day),
        parties: known(parties),
    });
    let stated = stated.into_iter().filter_map(|r| {
        let trusted = r.rule_key.as_ref().and_then(|rule| trust.get(rule));
        let sure = r.status == "accepted" || trusted == Some(&Trust::Trusted);
        Some(Relation {
            fact: Some(r.id),
            from: *index.get(&r.subject)?,
            to: *index.get(&r.object)?,
            field: r.field,
            label: r.label,
            note: r.note,
            ended: r.end_text.is_some() && r.end_max.is_none_or(|end| end < today),
            start: r.start_text,
            end: r.end_text,
            start_day: r.start_min,
            end_day: r.end_max,
            standing: if sure {
                Standing::Stated
            } else {
                Standing::Proposed
            },
        })
    });
    let sides = sides.into_iter().filter_map(|(field, from, to)| {
        let (from, to) = (*index.get(&from)?, *index.get(&to)?);
        let tentative = nodes[from].tentative || nodes[to].tentative;
        Some(Relation {
            fact: None,
            from,
            to,
            field,
            label: None,
            note: None,
            start: None,
            end: None,
            start_day: None,
            end_day: None,
            ended: false,
            standing: if tentative {
                Standing::Proposed
            } else {
                Standing::Stated
            },
        })
    });
    let relations = each_once(stated.chain(sides).collect());
    let (papers, sessions) = (papers.collect(), sessions.collect());
    // Every pair of an archive is looked at: not on a thread that serves requests.
    Ok(
        tokio::task::spawn_blocking(move || Graph::new(nodes, papers, sessions, relations, today))
            .await?,
    )
}

async fn network_nodes(
    connection: &mut PgConnection,
    user_id: Uuid,
) -> Result<(Vec<Node>, HashMap<Uuid, Id>)> {
    let rows: Vec<(Uuid, String, String, bool, bool, bool)> = sqlx::query_as(
            "SELECT p.id, p.kind, p.name, p.tentative, p.off_diagram,
                    p.is_self OR EXISTS (SELECT 1 FROM parties m WHERE m.merged_into = p.id AND m.is_self)
             FROM parties p WHERE p.user_id = $1 AND p.merged_into IS NULL
             ORDER BY p.norm, p.id",
        )
        .bind(user_id)
        .fetch_all(connection)
        .await?;
    let index = rows.iter().enumerate().map(|(i, r)| (r.0, i)).collect();
    let nodes = rows
        .into_iter()
        .map(|(id, kind, name, tentative, off, is_self)| Node {
            id,
            kind: PartyKind::parse(&kind).unwrap_or(PartyKind::Person),
            name,
            tentative,
            is_self,
            off,
        })
        .collect();
    Ok((nodes, index))
}

async fn network_papers(connection: &mut PgConnection, user_id: Uuid) -> Result<Vec<PaperRow>> {
    let sql = format!(
            "SELECT m.document_id, m.parties, COALESCE(k.document_date, r.paper_day) AS day,
                    d.created_at::date AS added, r.paper_number
             FROM (SELECT document_id, ARRAY_AGG(party) AS parties FROM ({MEMBERS_OF_PAPERS}) l
                   GROUP BY document_id) m
             JOIN documents d ON d.id = m.document_id
             LEFT JOIN document_profiles k ON k.document_id = m.document_id
             LEFT JOIN document_readings r ON r.document_id = m.document_id
             WHERE NOT EXISTS (SELECT 1 FROM photos f WHERE f.document_id = m.document_id AND f.is_photo)
             ORDER BY m.document_id"
        );
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(user_id)
        .fetch_all(connection)
        .await?)
}

/// Who is on the photos of one occasion, and its first day.
async fn network_sessions(
    connection: &mut PgConnection,
    user_id: Uuid,
) -> Result<Vec<(NaiveDate, Vec<Uuid>)>> {
    let sql = format!(
            "WITH gaps AS (
                 SELECT document_id, taken_at,
                        taken_at - LAG(taken_at) OVER (ORDER BY taken_at, document_id) > make_interval(hours => $2)
                            AS new
                 FROM photos WHERE user_id = $1 AND is_photo
             ), sessions AS (
                 SELECT document_id, taken_at,
                        COUNT(*) FILTER (WHERE new) OVER (ORDER BY taken_at, document_id) AS session
                 FROM gaps
             )
             SELECT MIN(s.taken_at)::date, ARRAY_AGG(DISTINCT m.party)
             FROM ({MEMBERS_OF_PAPERS}) m JOIN sessions s ON s.document_id = m.document_id
             GROUP BY s.session ORDER BY s.session"
        );
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(user_id)
        .bind(SESSION_HOURS)
        .fetch_all(connection)
        .await?)
}

async fn network_relations(
    connection: &mut PgConnection,
    user_id: Uuid,
) -> Result<Vec<RelationRow>> {
    Ok(sqlx::query_as(
            "SELECT f.id, COALESCE(a.merged_into, a.id) AS subject, COALESCE(b.merged_into, b.id) AS object,
                    f.field, f.label, f.note, f.start_text, f.start_min, f.end_text, f.end_max, f.status, f.rule_key
             FROM party_facts f JOIN parties a ON a.id = f.party_id JOIN parties b ON b.id = f.related_party_id
             WHERE f.user_id = $1 AND f.status <> 'rejected' AND f.field = ANY($2)
             UNION ALL
             SELECT f.id, COALESCE(a.merged_into, a.id, s.party_id), o.party_id,
                    f.field, f.label, f.note, f.start_text, f.start_min, f.end_text, f.end_max, f.status, f.rule_key
             FROM party_facts f
             JOIN document_entities o ON o.document_id = f.document_id AND o.norm = f.norm
                  AND o.kind IN ('person', 'organization') AND o.party_id IS NOT NULL
             LEFT JOIN parties a ON a.id = f.party_id
             LEFT JOIN document_entities s ON s.document_id = f.document_id AND s.kind = f.subject_kind
                  AND s.norm = f.subject_norm
             WHERE f.user_id = $1 AND f.status = 'proposed' AND f.related_party_id IS NULL AND f.field = ANY($2)
               AND COALESCE(a.id, s.party_id) IS NOT NULL",
        )
        .bind(user_id)
        .bind(relation_fields())
        .fetch_all(connection)
        .await?)
}

/// The two sides of each contract and sale: `(field, from, to)`.
async fn network_sides(
    connection: &mut PgConnection,
    user_id: Uuid,
) -> Result<Vec<(String, Uuid, Uuid)>> {
    let sql = format!(
            "WITH sides AS (
                 SELECT m.document_id, m.party, r.role FROM ({MEMBERS_OF_PAPERS}) m, unnest(m.roles) AS r(role)
                 WHERE m.roles && ARRAY['party_a', 'party_b', 'buyer', 'seller']
                   AND r.role IN ('party_a', 'party_b', 'buyer', 'seller')
             )
             SELECT DISTINCT CASE WHEN a.role = 'party_a' THEN '{SIGNED}' ELSE '{SOLD}' END, a.party, b.party
             FROM sides a JOIN sides b ON b.document_id = a.document_id AND b.party <> a.party
               AND (a.role, b.role) IN (('party_a', 'party_b'), ('seller', 'buyer'))"
        );
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(user_id)
        .fetch_all(connection)
        .await?)
}

#[derive(FromRow)]
struct PaperRow {
    document_id: Uuid,
    parties: Vec<Uuid>,
    day: Option<NaiveDate>,
    added: NaiveDate,
    paper_number: Option<String>,
}

#[derive(FromRow)]
struct RelationRow {
    id: Uuid,
    subject: Uuid,
    object: Uuid,
    field: String,
    label: Option<String>,
    note: Option<String>,
    start_text: Option<String>,
    start_min: Option<NaiveDate>,
    end_text: Option<String>,
    end_max: Option<NaiveDate>,
    status: String,
    rule_key: Option<String>,
}
