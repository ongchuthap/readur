//! Which record a name is, when neither a number nor an earlier decision says so.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use anyhow::Result;
use chrono::{Datelike, NaiveDate};
use serde_json::Value;
use sqlx::{FromRow, Postgres, Transaction};
use uuid::Uuid;

use super::reading::{enabled, Known, Seen};
use crate::linking::numbers::ward_of;
use crate::linking::persons::named_female;
use crate::linking::score::{self, Candidate, Clue, Learned, Traits, Weighed};
use crate::linking::text::{accented, same_accents};
use crate::parties::catalogue::PartyKind;

/// A document whose names are settled, with what the user said about who it concerns.
pub(in crate::db) struct Paper<'a> {
    pub id: Uuid,
    pub user_id: Uuid,
    pub by_hand: &'a [Uuid],
    /// Records the user took off it.
    pub removed: &'a [Uuid],
}

/// Records weighed for one name.
const MAX_WEIGHED: usize = 12;
/// Papers looked at for how a name is written best.
const MAX_SPELLINGS: i32 = 200;
/// Records kept with a name to choose from.
const MAX_KEPT: usize = 4;

/// Something a document prints that exactly one record holds: `(record, what is printed)`.
pub(in crate::db) async fn contacts_held(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    document_id: Uuid,
) -> Result<Vec<(Uuid, String)>> {
    Ok(sqlx::query_as(
        "SELECT MIN(COALESCE(p.merged_into, p.id)::text)::uuid, MIN(f.value)
         FROM document_entities e
         JOIN party_facts f ON f.user_id = e.user_id AND f.field = e.kind AND f.norm = e.norm
                           AND f.status = 'accepted'
         JOIN parties p ON p.id = f.party_id
         WHERE e.document_id = $1 AND e.user_id = $2 AND e.kind IN ('phone', 'email')
         GROUP BY e.kind, e.norm
         HAVING COUNT(DISTINCT COALESCE(p.merged_into, p.id)) = 1",
    )
    .bind(document_id)
    .bind(user_id)
    .fetch_all(&mut **tx)
    .await?)
}

#[derive(FromRow)]
struct Entity {
    kind: String,
    name: String,
    norm: String,
    number: Option<String>,
    found: Value,
}

impl Entity {
    /// What the paper says about the name, from whichever source read it.
    fn seen(&self) -> Seen {
        let of = |source: &str| -> Option<Seen> {
            serde_json::from_value(self.found.get(source)?.clone()).ok()
        };
        of("rule").or_else(|| of("known")).unwrap_or_default()
    }

    fn traits(&self) -> Traits {
        let seen = self.seen();
        Traits {
            birth: seen.birth,
            birth_year: seen.year,
            phones: seen.phones,
            emails: seen.emails,
            wards: seen.ward.into_iter().collect(),
            female: seen.female,
        }
    }
}

async fn entities(
    tx: &mut Transaction<'_, Postgres>,
    document_id: Uuid,
    names: &[(&str, &str)],
) -> Result<Vec<Entity>> {
    let (kinds, norms): (Vec<&str>, Vec<&str>) = names.iter().copied().unzip();
    Ok(sqlx::query_as(
        "SELECT e.kind, e.name, e.norm, e.number, e.found
         FROM unnest($2::text[], $3::text[]) AS n(kind, norm)
         JOIN document_entities e ON e.document_id = $1 AND e.kind = n.kind AND e.norm = n.norm
         ORDER BY e.kind, e.norm",
    )
    .bind(document_id)
    .bind(kinds)
    .bind(norms)
    .fetch_all(&mut **tx)
    .await?)
}

#[derive(Default)]
struct Recorded {
    traits: Traits,
    /// ID numbers and tax codes.
    numbers: Vec<String>,
}

/// What is recorded about people that a paper could also say.
async fn recorded(
    tx: &mut Transaction<'_, Postgres>,
    parties: &[Uuid],
) -> Result<HashMap<Uuid, Recorded>> {
    #[derive(FromRow)]
    struct Fact {
        party_id: Uuid,
        name: String,
        field: String,
        value: String,
        norm: String,
        start_min: Option<NaiveDate>,
        start_max: Option<NaiveDate>,
    }
    let facts: Vec<Fact> = sqlx::query_as(
        "SELECT r.id AS party_id, r.norm AS name, f.field, f.value, f.norm, f.start_min, f.start_max
         FROM party_facts f JOIN parties p ON p.id = f.party_id
         JOIN parties r ON r.id = COALESCE(p.merged_into, p.id)
         WHERE r.id = ANY($1) AND f.status = 'accepted'
           AND (f.field IN ('birth.date', 'gender', 'phone', 'email', 'id.national', 'id.tax')
                OR f.field LIKE 'address.%')",
    )
    .bind(parties)
    .fetch_all(&mut **tx)
    .await?;
    let mut all: HashMap<Uuid, Recorded> = HashMap::new();
    for fact in facts {
        let own = all.entry(fact.party_id).or_default();
        let traits = &mut own.traits;
        if traits.female.is_none() {
            traits.female = named_female(&fact.name);
        }
        match fact.field.as_str() {
            "birth.date" => {
                if let (Some(from), Some(to)) = (fact.start_min, fact.start_max) {
                    traits.birth = traits.birth.or((from == to).then_some(from));
                    let year = (from.year() == to.year()).then_some(from.year());
                    traits.birth_year = traits.birth_year.or(year);
                }
            }
            "gender" => {
                traits.female = match fact.norm.as_str() {
                    "nu" | "female" | "f" | "woman" => Some(true),
                    "nam" | "male" | "m" | "man" => Some(false),
                    _ => traits.female,
                }
            }
            "phone" => traits.phones.push(fact.norm),
            "email" => traits.emails.push(fact.norm),
            "id.national" | "id.tax" => own.numbers.push(fact.norm),
            _ => traits.wards.extend(ward_of(&fact.value)),
        }
    }
    Ok(all)
}

/// Of names already given to a record by a decision or by name, those whose year of birth or
/// sex in this document is another than the record's.
pub(in crate::db) async fn contradicted(
    tx: &mut Transaction<'_, Postgres>,
    document_id: Uuid,
    given: &[(String, String, Uuid)],
) -> Result<HashSet<String>> {
    let people: Vec<_> = given.iter().filter(|g| g.0 == "person").collect();
    if people.is_empty() {
        return Ok(HashSet::new());
    }
    let ids: Vec<Uuid> = people.iter().map(|g| g.2).collect();
    let names: Vec<(&str, &str)> = people
        .iter()
        .map(|g| (g.0.as_str(), g.1.as_str()))
        .collect();
    let recorded = recorded(tx, &ids).await?;
    let printed = entities(tx, document_id, &names).await?;
    let other = |entity: &Entity| {
        let party = people.iter().find(|g| g.1 == entity.norm)?.2;
        let own = &recorded.get(&party)?.traits;
        let seen = entity.traits();
        let year = |t: &Traits| t.birth.map(|d| d.year()).or(t.birth_year);
        let years = matches!((year(&seen), year(own)), (Some(a), Some(b)) if a != b);
        let sexes = matches!((seen.female, own.female), (Some(a), Some(b)) if a != b);
        (years || sexes || entity.seen().several).then(|| entity.norm.clone())
    };
    Ok(printed.iter().filter_map(other).collect())
}

/// How often each clue agreed where the user said who a name is, each decision counted once.
async fn learned(tx: &mut Transaction<'_, Postgres>, user_id: Uuid) -> Result<Learned> {
    let rows: Vec<(String, bool, i64)> = sqlx::query_as(
        "SELECT c->>'clue', (c->>'agrees')::boolean, COUNT(DISTINCT (d.kind, d.norm, d.party_id))
         FROM match_decisions d, jsonb_array_elements(d.clues) c
         WHERE d.user_id = $1 AND d.same GROUP BY 1, 2",
    )
    .bind(user_id)
    .fetch_all(&mut **tx)
    .await?;
    let seen = |clue: &str, agrees: bool| -> f64 {
        let same = |r: &&(String, bool, i64)| r.0 == clue && r.1 == agrees;
        rows.iter().find(same).map_or(0.0, |r| r.2 as f64)
    };
    let [name, plain, near] = ["name", "plain_name", "near_name"].map(|clue| seen(clue, true));
    let names = name + plain + near;
    let (day, year) = (seen("birth_date", true), seen("birth_year", true));
    let (other_day, other_year) = (seen("birth_date", false), seen("birth_year", false));
    let ward = seen("ward", true);
    // The other clues are only noted when they agree, or only when not.
    Ok(Learned(HashMap::from([
        (Clue::Name, (name, names)),
        (Clue::PlainName, (plain, names)),
        (Clue::NearName, (near, names)),
        (Clue::BirthDate, (day, day + other_day + other_year)),
        (
            Clue::BirthYear,
            (day + other_day + year, day + other_day + year + other_year),
        ),
        (Clue::Ward, (ward, ward + seen("ward", false))),
    ])))
}

/// For each candidate the settled records it is known to have to do with, and the share of the
/// documents they are in.
async fn acquaintances(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    document_id: Uuid,
    candidates: &[Uuid],
    settled: &[Uuid],
) -> Result<HashMap<Uuid, Vec<(Uuid, f64)>>> {
    let mut all: HashMap<Uuid, Vec<(Uuid, f64)>> = HashMap::new();
    if candidates.is_empty() || settled.is_empty() {
        return Ok(all);
    }
    let rows: Vec<(Uuid, Uuid, f64)> = sqlx::query_as(
        "WITH members AS (
             SELECT id, COALESCE(merged_into, id) AS record FROM parties
             WHERE id = ANY($3) OR merged_into = ANY($3) OR id = ANY($4) OR merged_into = ANY($4)
         ), papers AS (
             SELECT m.record, l.document_id FROM members m JOIN document_parties l ON l.party_id = m.id
             WHERE NOT l.dismissed
         ), met AS (
             SELECT DISTINCT a.record AS one, b.record AS other
             FROM papers a JOIN papers b ON b.document_id = a.document_id
             WHERE a.record = ANY($3) AND b.record = ANY($4) AND a.document_id <> $2
             UNION
             SELECT a.record, b.record
             FROM party_facts f JOIN members a ON f.party_id = a.id JOIN members b ON f.related_party_id = b.id
             WHERE f.status = 'accepted' AND a.record = ANY($3) AND b.record = ANY($4)
             UNION
             SELECT b.record, a.record
             FROM party_facts f JOIN members a ON f.party_id = a.id JOIN members b ON f.related_party_id = b.id
             WHERE f.status = 'accepted' AND b.record = ANY($3) AND a.record = ANY($4)
         )
         SELECT m.one, m.other,
                (SELECT COUNT(DISTINCT p.document_id) FROM papers p WHERE p.record = m.other)::float8
                    / GREATEST((SELECT COUNT(*) FROM document_readings WHERE user_id = $1), 1)
         FROM met m WHERE m.one <> m.other ORDER BY m.one, m.other",
    )
    .bind(user_id)
    .bind(document_id)
    .bind(candidates)
    .bind(settled)
    .fetch_all(&mut **tx)
    .await?;
    for (one, other, share) in rows {
        all.entry(one).or_default().push((other, share));
    }
    Ok(all)
}

/// How a printed name compares with a record's of the same letters.
fn same_letters(printed: &str, own: &str) -> Clue {
    if same_accents(printed, own) {
        Clue::Name
    } else if accented(printed) && accented(own) {
        // "Hùng" and "Hưng": two names, unless recognition got an accent wrong.
        Clue::NearName
    } else {
        Clue::PlainName
    }
}

/// Weighs the records each open name could be, notes the outcome with the name, and returns the
/// record of each name that is beyond doubt. `settled` are the records the document is about
/// already; none of them is given to a second name.
pub(in crate::db) async fn likely_records(
    tx: &mut Transaction<'_, Postgres>,
    paper: &Paper<'_>,
    open: &[(&str, &str)],
    settled: &[Uuid],
    known: Option<&Known>,
) -> Result<HashMap<(String, String), Uuid>> {
    let (user_id, document_id) = (paper.user_id, paper.id);
    let mut likely = HashMap::new();
    sqlx::query(
        "UPDATE document_entities SET bits = NULL, why = NULL, ask = FALSE
         WHERE document_id = $1 AND (bits IS NOT NULL OR why IS NOT NULL OR ask)",
    )
    .bind(document_id)
    .execute(&mut **tx)
    .await?;
    if open.is_empty() || !enabled(tx, user_id).await? {
        return Ok(likely);
    }
    let loaded;
    let known = match known {
        Some(known) => known,
        None => {
            loaded = Arc::new(Known::load(tx, user_id).await?);
            &*loaded
        }
    };
    let names = entities(tx, document_id, open).await?;
    let mut candidates: Vec<Vec<(Uuid, Clue)>> = Vec::with_capacity(names.len());
    for name in &names {
        let kind = PartyKind::parse(&name.kind).unwrap_or(PartyKind::Person);
        let mut found: Vec<(Uuid, Clue)> = Vec::new();
        let same = known.directory.named(kind, &name.name);
        let same = same
            .into_iter()
            .map(|k| (k.party, same_letters(&name.name, &k.name)));
        let near = known.directory.nearly_named(kind, &name.name);
        for (party, clue) in same.chain(near.into_iter().map(|k| (k.party, Clue::NearName))) {
            if paper.removed.contains(&party) {
                continue;
            }
            match found.iter().position(|(p, _)| *p == party) {
                Some(i) => found[i].1 = found[i].1.min(clue),
                None if found.len() < MAX_WEIGHED => found.push((party, clue)),
                None => {}
            }
        }
        candidates.push(found);
    }
    let mut ids: Vec<Uuid> = candidates.iter().flatten().map(|(p, _)| *p).collect();
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() {
        return Ok(likely);
    }
    let recorded = recorded(tx, &ids).await?;
    let learned = learned(tx, user_id).await?;
    let friends = acquaintances(tx, user_id, document_id, &ids, settled).await?;
    let nothing = Recorded::default();
    let mut weighed: Vec<Vec<Weighed>> = Vec::with_capacity(names.len());
    for (name, candidates) in names.iter().zip(&candidates) {
        let printed = name.traits();
        let frequency = known.frequencies.of(&name.norm);
        let weigh = |(party, clue): &(Uuid, Clue)| {
            let own = recorded.get(party).unwrap_or(&nothing);
            // Another ID number of the same sort: somebody else.
            let other = name.number.as_ref().is_some_and(|number| {
                let mut sort = own
                    .numbers
                    .iter()
                    .filter(|n| n.len() == number.len())
                    .peekable();
                sort.peek().is_some() && sort.all(|n| n != number)
            });
            let candidate = Candidate {
                party: *party,
                name: *clue,
                traits: own.traits.clone(),
                acquaintances: friends.get(party).cloned().unwrap_or_default(),
            };
            let people = known.frequencies.people();
            (!other).then(|| score::weigh(&printed, &candidate, frequency, people, &learned))
        };
        let mut found: Vec<Weighed> = candidates.iter().filter_map(weigh).collect();
        let sure = score::decide(&mut found).map(|w| w.party);
        // The only organisation with this name, shortened another way.
        let only = match (&found[..], candidates.first()) {
            ([one], Some((_, Clue::Name | Clue::PlainName))) if name.kind == "organization" => {
                Some(one.party)
            }
            _ => None,
        };
        let sure = sure.or(only);
        if let Some(party) = sure.filter(|p| !settled.contains(p) && !name.seen().several) {
            likely.insert((name.kind.clone(), name.norm.clone()), party);
        }
        weighed.push(found);
    }
    // One record cannot be two people of one paper.
    let mut times: HashMap<Uuid, usize> = HashMap::new();
    for party in likely.values() {
        *times.entry(*party).or_default() += 1;
    }
    likely.retain(|_, party| times[party] == 1);
    note(tx, document_id, &names, &weighed).await?;
    Ok(likely)
}

/// Keeps with each name what its likeliest records are and why, and whether to ask about it.
async fn note(
    tx: &mut Transaction<'_, Postgres>,
    document_id: Uuid,
    names: &[Entity],
    weighed: &[Vec<Weighed>],
) -> Result<()> {
    let notes: Vec<Value> = names
        .iter()
        .zip(weighed)
        .map(|(name, weighed)| {
            let kept: Vec<Value> = weighed
                .iter()
                .take(MAX_KEPT)
                .map(|w| serde_json::json!({"party_id": w.party, "bits": w.bits, "reasons": w.reasons}))
                .collect();
            let best = weighed.first();
            serde_json::json!({
                "kind": name.kind, "norm": name.norm,
                "bits": best.map(|w| w.bits),
                "why": (!kept.is_empty()).then_some(kept),
                "ask": best.is_some_and(|w| w.bits >= 0.0 || !w.contradicted()),
            })
        })
        .collect();
    sqlx::query(
        "UPDATE document_entities e SET bits = n.bits, why = n.why, ask = n.ask
         FROM jsonb_to_recordset($2) AS n(kind TEXT, norm TEXT, bits REAL, why JSONB, ask BOOLEAN)
         WHERE e.document_id = $1 AND e.kind = n.kind AND e.norm = n.norm",
    )
    .bind(document_id)
    .bind(Value::Array(notes))
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// What was decided about one name of a document.
pub(in crate::db) struct Kept<'a> {
    pub kind: &'a str,
    pub norm: &'a str,
    pub party: Option<Uuid>,
    /// `number`, `decided`, `name` or `likely`.
    pub by: &'static str,
}

/// Points each name of a document to its record, and one without a record to a tentative one:
/// that of the same number, or of the same name.
pub(in crate::db) async fn keep_records(
    tx: &mut Transaction<'_, Postgres>,
    paper: &Paper<'_>,
    names: Vec<Kept<'_>>,
) -> Result<()> {
    let (user_id, document_id) = (paper.user_id, paper.id);
    let before: Vec<Uuid> = sqlx::query_scalar(
        "SELECT e.party_id FROM document_entities e JOIN parties p ON p.id = e.party_id
         WHERE e.document_id = $1 AND p.tentative",
    )
    .bind(document_id)
    .fetch_all(&mut **tx)
    .await?;
    let names: Vec<Value> = names
        .iter()
        .map(|n| {
            let by = (n.party.is_some() || n.by == "decided").then_some(n.by);
            serde_json::json!({"kind": n.kind, "norm": n.norm, "party_id": n.party, "by": by})
        })
        .collect();
    sqlx::query(
        "UPDATE document_entities e
         SET party_id = n.party_id, settled_by = n.by, ask = e.ask AND n.by IS NULL
         FROM jsonb_to_recordset($2) AS n(kind TEXT, norm TEXT, party_id UUID, by TEXT)
         WHERE e.document_id = $1 AND e.kind = n.kind AND e.norm = n.norm",
    )
    .bind(document_id)
    .bind(Value::Array(names))
    .execute(&mut **tx)
    .await?;
    if enabled(tx, user_id).await? {
        give_tentative(tx, user_id, document_id).await?;
    }
    // Those this document no longer needs, and those made for a name that joined another.
    sqlx::query(
        "DELETE FROM parties p
         WHERE p.id IN (SELECT unnest($3::uuid[]) UNION
                        SELECT t.id FROM document_entities e
                        JOIN parties t ON t.kind = e.kind AND t.norm = e.norm AND t.user_id = $2 AND t.tentative
                        WHERE e.document_id = $1)
           AND p.user_id = $2 AND p.tentative
           AND NOT EXISTS (SELECT 1 FROM document_entities e WHERE e.party_id = p.id)",
    )
    .bind(document_id)
    .bind(user_id)
    .bind(before)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn give_tentative(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    document_id: Uuid,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO parties (user_id, kind, name, norm, tentative)
         SELECT $2, e.kind, e.name, e.norm, TRUE FROM document_entities e
         WHERE e.document_id = $1 AND e.party_id IS NULL AND e.settled_by IS NULL
           AND e.kind IN ('person', 'organization')
         ON CONFLICT (user_id, kind, norm) WHERE tentative DO NOTHING",
    )
    .bind(document_id)
    .bind(user_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "UPDATE document_entities e SET party_id = COALESCE(
             (SELECT o.party_id FROM document_entities o JOIN parties t ON t.id = o.party_id
              WHERE o.user_id = $2 AND o.kind = e.kind AND o.number = e.number AND t.tentative
                AND o.document_id <> $1
              ORDER BY t.created_at, t.id LIMIT 1),
             p.id)
         FROM parties p
         WHERE e.document_id = $1 AND e.party_id IS NULL AND e.settled_by IS NULL
           AND p.user_id = $2 AND p.kind = e.kind AND p.norm = e.norm AND p.tentative",
    )
    .bind(document_id)
    .bind(user_id)
    .execute(&mut **tx)
    .await?;
    // Recognition loses an accent now and then: the commonest way of writing it is right.
    sqlx::query(
        "UPDATE parties p SET name = (
             SELECT o.name FROM (SELECT name FROM document_entities
                                 WHERE party_id = p.id AND norm = p.norm LIMIT $2) o
             GROUP BY o.name ORDER BY COUNT(*) DESC, OCTET_LENGTH(o.name) DESC, o.name LIMIT 1)
         FROM document_entities e
         WHERE e.document_id = $1 AND p.id = e.party_id AND p.tentative AND p.norm = e.norm
           AND p.name <> e.name",
    )
    .bind(document_id)
    .bind(MAX_SPELLINGS)
    .execute(&mut **tx)
    .await?;
    Ok(())
}
