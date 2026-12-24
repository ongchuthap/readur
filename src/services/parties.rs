//! Rules for people and organisations, shared by the REST routes and the MCP tools.

use std::collections::{HashMap, HashSet};

use chrono::{Datelike, Local};
use uuid::Uuid;

use super::knowledge::{bad_request, internal};
use crate::{
    db::parties::StoredFact,
    errors::ApiError,
    models::parties::{
        DocumentParties, DocumentParty, DuplicatePair, FactDocument, FactInput, ImportOutcome,
        IncomingRelation, Mention, MentionAction, PartyDocumentPage, PartyFact, PartyListQuery,
        PartyOrder, PartyPage, PartyRecord, PartyRef, PartyReview, SettleMention, UpcomingDate,
    },
    parties::{
        catalogue::{self, Field, FieldShape, PartyKind},
        dates::{self, Span},
        exchange::{self, Entry, Exported},
        facts::{NewFact, Origin},
        identifiers, life,
        matching::could_be_one,
    },
    utils::{
        accents::plain_words,
        bounds::{check_text, clamp_page, MAX_BULK_IDS},
    },
    AppState,
};

const MAX_NAME_CHARS: usize = 300;
/// Names, proposals and pairs shown at once in the review queue.
const MAX_REVIEW: i64 = 100;
const MAX_IMPORT: usize = 5000;
pub const MAX_DAYS_AHEAD: u32 = 400;

fn party_name(name: &str) -> Result<String, ApiError> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() || !check_text(&name, MAX_NAME_CHARS) {
        return Err(bad_request(format!(
            "A name has between 1 and {MAX_NAME_CHARS} characters"
        )));
    }
    Ok(name)
}

/// The id of the record `id` is read through, or a 404.
async fn record_id(
    state: &AppState,
    user_id: Uuid,
    id: Uuid,
) -> Result<(Uuid, PartyKind), ApiError> {
    let header = state.db.party_header(user_id, id).await;
    let header = header
        .map_err(|e| internal("load the record", e))?
        .ok_or(ApiError::NotFound)?;
    Ok((header.id, kind_of(&header.kind)))
}

/// The column is limited to the two kinds by the schema.
fn kind_of(value: &str) -> PartyKind {
    PartyKind::parse(value).unwrap_or(PartyKind::Person)
}

pub async fn list(
    state: &AppState,
    user_id: Uuid,
    query: PartyListQuery,
) -> Result<PartyPage, ApiError> {
    let (limit, offset) = clamp_page(query.limit, query.offset, 50, 200);
    let wanted = query
        .query
        .as_deref()
        .map(str::trim)
        .filter(|q| !q.is_empty());
    let exact: Vec<String> = wanted
        .map(|q| {
            let plain = q.chars().filter(|c| c.is_alphanumeric());
            vec![
                plain.flat_map(char::to_uppercase).collect(),
                identifiers::phone(q),
                q.to_lowercase(),
            ]
        })
        .unwrap_or_default()
        .into_iter()
        .filter(|v| v.len() >= 6)
        .collect();
    let (parties, total) = state
        .db
        .list_parties(
            user_id,
            query.kind,
            wanted,
            &exact,
            query.order.unwrap_or_default(),
            limit,
            offset,
        )
        .await
        .map_err(|e| internal("list the records", e))?;
    Ok(PartyPage { parties, total })
}

/// The whole record. `id` may be of a record merged into it. Secret values are masked unless
/// `reveal`.
pub async fn load(
    state: &AppState,
    user_id: Uuid,
    id: Uuid,
    reveal: bool,
) -> Result<PartyRecord, ApiError> {
    let failed = |e| internal("load the record", e);
    let db = &state.db;
    let header = db
        .party_header(user_id, id)
        .await
        .map_err(failed)?
        .ok_or(ApiError::NotFound)?;
    let kind = kind_of(&header.kind);
    let (facts, incoming, merged) = tokio::try_join!(
        db.party_facts(header.id),
        db.incoming_relations(header.id),
        db.merged_parties(header.id),
    )
    .map_err(failed)?;
    let incoming = incoming
        .into_iter()
        .filter_map(|f| {
            let party = f.party();
            let label = catalogue::field(party.kind, &f.field)?.inverse.clone()?;
            Some(IncomingRelation {
                fact_id: f.id,
                field: f.field,
                party,
                label,
                value: f.value,
                start: f.start_text,
                end: f.end_text,
            })
        })
        .collect();
    let warnings = warnings(kind, &facts);
    Ok(PartyRecord {
        id: header.id,
        kind,
        name: header.name,
        life: life::life(&facts, Local::now().date_naive()),
        facts: facts
            .into_iter()
            .map(|f| {
                let warning = warnings.get(&f.id).copied();
                shown(f, reveal, warning)
            })
            .collect(),
        incoming,
        merged,
        document_count: header.document_count,
        created_at: header.created_at,
        updated_at: header.updated_at,
    })
}

/// Numbers that do not add up, by fact.
fn warnings(kind: PartyKind, facts: &[StoredFact]) -> HashMap<Uuid, &'static str> {
    let accepted = |field: &str| {
        facts
            .iter()
            .find(|f| f.field == field && f.status == "accepted")
    };
    let born = accepted("birth.date").and_then(|f| {
        let (min, max) = f.start_min.zip(f.start_max)?;
        (chrono::Datelike::year(&min) == chrono::Datelike::year(&max)).then_some(min)
    });
    let female = accepted("gender").and_then(|f| match f.norm.as_str() {
        "nu" | "female" | "f" => Some(true),
        "nam" | "male" | "m" => Some(false),
        _ => None,
    });
    facts
        .iter()
        .filter_map(|f| {
            let problem = match (kind, f.field.as_str()) {
                (PartyKind::Person, "id.national") => {
                    identifiers::personal_id_problem(&f.norm, born, female)
                }
                (PartyKind::Organization, "id.tax") if !identifiers::is_tax_code(&f.norm) => {
                    Some("tax_code")
                }
                _ => None,
            };
            Some((f.id, problem?))
        })
        .collect()
}

fn shown(f: StoredFact, reveal: bool, warning: Option<&'static str>) -> PartyFact {
    let party = f.party();
    let secret = catalogue::field(party.kind, &f.field).is_some_and(|field| field.secret);
    let masked = secret && !reveal;
    let hide = |v: Option<String>| v.map(|v| if masked { mask(&v) } else { v });
    // The document's words hold the value too.
    let open = |v: Option<String>| v.filter(|_| !masked);
    PartyFact {
        id: f.id,
        related: f.related().filter(|_| !masked),
        party,
        field: f.field,
        label: f.label,
        value: if masked { mask(&f.value) } else { f.value },
        start: f.start_text,
        start_min: f.start_min,
        start_max: f.start_max,
        end: f.end_text,
        end_min: f.end_min,
        end_max: f.end_max,
        place: open(f.place),
        number: hide(f.number),
        issuer: f.issuer,
        note: open(f.note),
        document: f
            .document_id
            .zip(f.document_name)
            .map(|(id, name)| FactDocument { id, name }),
        quote: open(f.quote),
        origin: f.origin,
        status: f.status,
        masked,
        warning: warning.map(Into::into),
        created_at: f.created_at,
        updated_at: f.updated_at,
    }
}

/// The last three characters of a long value, so that two of them can be told apart.
fn mask(value: &str) -> String {
    let count = value.chars().count();
    match count {
        0 => String::new(),
        1..8 => "••••".into(),
        _ => format!("••••{}", value.chars().skip(count - 3).collect::<String>()),
    }
}

/// `text` with its end only, if it is a number that identifies a person: every long number of a
/// person, and the 12 digits a household business has from its owner.
fn number_shown(kind: PartyKind, text: String, reveal: bool) -> String {
    const PERSONAL_ID_DIGITS: usize = 12;
    let digits = text.chars().filter(char::is_ascii_digit).count();
    let personal = match kind {
        PartyKind::Person => digits >= identifiers::MIN_IDENTIFIER_CHARS,
        PartyKind::Organization => digits == PERSONAL_ID_DIGITS,
    };
    if personal && !reveal {
        mask(&text)
    } else {
        text
    }
}

fn concealed(mention: Mention, reveal: bool) -> Mention {
    let numbers = mention.numbers.into_iter();
    Mention {
        numbers: numbers
            .map(|n| number_shown(mention.kind, n, reveal))
            .collect(),
        ..mention
    }
}

/// Checks a fact and that what it points to is the user's.
async fn checked(
    state: &AppState,
    user_id: Uuid,
    kind: PartyKind,
    input: FactInput,
) -> Result<NewFact, ApiError> {
    let fact = NewFact::read(kind, input).map_err(bad_request)?;
    let owned = state
        .db
        .owns_party_references(user_id, fact.related_party_id, fact.document_id)
        .await
        .map_err(|e| internal("check the fact", e))?;
    if !owned {
        return Err(bad_request(
            "The related record or the document does not exist",
        ));
    }
    Ok(fact)
}

pub async fn create(
    state: &AppState,
    user_id: Uuid,
    kind: PartyKind,
    name: &str,
    facts: Vec<FactInput>,
) -> Result<PartyRecord, ApiError> {
    let name = party_name(name)?;
    let mut read = Vec::new();
    for input in facts {
        read.push(checked(state, user_id, kind, input).await?);
    }
    let id = state
        .db
        .create_party(user_id, kind, &name, &read)
        .await
        .map_err(|e| internal("create the record", e))?;
    changed(state, user_id, id).await?;
    load(state, user_id, id, false).await
}

/// Brings documents and relations in line with a record that was made or changed.
async fn changed(state: &AppState, user_id: Uuid, id: Uuid) -> Result<(), ApiError> {
    let settled = state.db.settle_documents_of_party(user_id, id).await;
    settled.map_err(|e| internal("link the record's documents", e))
}

pub async fn rename(
    state: &AppState,
    user_id: Uuid,
    id: Uuid,
    name: &str,
) -> Result<PartyRecord, ApiError> {
    let name = party_name(name)?;
    let (id, _) = record_id(state, user_id, id).await?;
    let renamed = state.db.rename_party(user_id, id, &name).await;
    if !renamed.map_err(|e| internal("rename the record", e))? {
        return Err(ApiError::NotFound);
    }
    changed(state, user_id, id).await?;
    load(state, user_id, id, false).await
}

pub async fn delete(state: &AppState, user_id: Uuid, id: Uuid) -> Result<(), ApiError> {
    let deleted = state.db.delete_party(user_id, id).await;
    match deleted.map_err(|e| internal("delete the record", e))? {
        true => Ok(()),
        false => Err(ApiError::NotFound),
    }
}

/// Adds a fact. A field that holds one value must be free.
pub async fn add_fact(
    state: &AppState,
    user_id: Uuid,
    id: Uuid,
    input: FactInput,
) -> Result<PartyRecord, ApiError> {
    let (id, kind) = record_id(state, user_id, id).await?;
    let fact = checked(state, user_id, kind, input).await?;
    if fact.related_party_id == Some(id) {
        return Err(bad_request("A record cannot be related to itself"));
    }
    if let Some(field) = catalogue::field(kind, &fact.field).filter(|f| !f.many) {
        let known = state.db.party_facts(id).await;
        let known = known.map_err(|e| internal("load the record", e))?;
        if let Some(current) = known
            .iter()
            .find(|f| f.field == field.key && f.status == "accepted")
        {
            return Err(ApiError::Conflict {
                message: format!(
                    "{} already has a value; change fact {} instead",
                    field.key, current.id
                ),
            });
        }
    }
    let added = state.db.add_party_facts(user_id, id, &[fact]).await;
    if added.map_err(|e| internal("save the fact", e))? == 0 {
        return Err(ApiError::Conflict {
            message: "The record already says this, or it was rejected before".into(),
        });
    }
    changed(state, user_id, id).await?;
    load(state, user_id, id, false).await
}

/// Changes a fact by a merge patch of [`FactInput`]: absent members stay, null clears one.
pub async fn update_fact(
    state: &AppState,
    user_id: Uuid,
    fact_id: Uuid,
    patch: serde_json::Map<String, serde_json::Value>,
) -> Result<PartyRecord, ApiError> {
    let failed = |e| internal("save the fact", e);
    let stored = state.db.party_fact(user_id, fact_id).await;
    let stored = stored.map_err(failed)?.ok_or(ApiError::NotFound)?;
    let party = stored.party();
    let current = FactInput {
        field: stored.field,
        label: stored.label,
        value: Some(stored.value),
        related_party_id: stored.related_id,
        start: stored.start_text,
        end: stored.end_text,
        place: stored.place,
        number: stored.number,
        issuer: stored.issuer,
        note: stored.note,
        document_id: stored.document_id,
    };
    let mut merged = serde_json::to_value(current).map_err(|e| internal("save the fact", e))?;
    if let Some(members) = merged.as_object_mut() {
        members.extend(patch);
    }
    let input: FactInput = serde_json::from_value(merged)
        .map_err(|e| bad_request(format!("The change is not valid: {e}")))?;
    let fact = checked(state, user_id, party.kind, input).await?;
    let updated = state.db.update_party_fact(user_id, fact_id, &fact).await;
    if !updated.map_err(failed)? {
        return Err(ApiError::NotFound);
    }
    changed(state, user_id, party.id).await?;
    load(state, user_id, party.id, false).await
}

pub async fn delete_fact(state: &AppState, user_id: Uuid, fact_id: Uuid) -> Result<(), ApiError> {
    let deleted = state.db.delete_party_fact(user_id, fact_id).await;
    match deleted.map_err(|e| internal("delete the fact", e))? {
        true => Ok(()),
        false => Err(ApiError::NotFound),
    }
}

pub async fn documents(
    state: &AppState,
    user_id: Uuid,
    id: Uuid,
    limit: Option<i64>,
    offset: Option<i64>,
) -> Result<PartyDocumentPage, ApiError> {
    let failed = |e| internal("list the record's documents", e);
    let (limit, offset) = clamp_page(limit, offset, 50, 200);
    let header = state.db.party_header(user_id, id).await.map_err(failed)?;
    let header = header.ok_or(ApiError::NotFound)?;
    let documents = state.db.party_documents(header.id, limit, offset).await;
    Ok(PartyDocumentPage {
        documents: documents.map_err(failed)?,
        total: header.document_count,
    })
}

/// Who a document concerns, and the names in it that belong to no record.
pub async fn of_document(
    state: &AppState,
    user_id: Uuid,
    document_id: Uuid,
) -> Result<DocumentParties, ApiError> {
    let failed = |e| internal("load the document's parties", e);
    let db = &state.db;
    let owned = db.owns_party_references(user_id, None, Some(document_id));
    if !owned.await.map_err(failed)? {
        return Err(ApiError::NotFound);
    }
    let parties = db.document_parties(user_id, document_id).await;
    let unsettled = db
        .unsettled_names(user_id, Some(document_id), None, MAX_REVIEW)
        .await;
    let parties = parties.map_err(failed)?.into_iter();
    let unsettled = unsettled.map_err(failed)?.0.into_iter();
    Ok(DocumentParties {
        parties: parties
            .map(|p| DocumentParty {
                reason: p.reason.map(|why| number_shown(p.party.kind, why, false)),
                ..p
            })
            .collect(),
        unsettled: unsettled.map(|m| concealed(m, false)).collect(),
    })
}

pub async fn link(
    state: &AppState,
    user_id: Uuid,
    document_id: Uuid,
    party_id: Uuid,
    roles: Option<Vec<String>>,
) -> Result<DocumentParties, ApiError> {
    if let Some(unknown) = roles.iter().flatten().find(|r| !catalogue::is_role(r)) {
        let known: Vec<&str> = catalogue::catalogue()
            .roles
            .iter()
            .map(|r| r.key.as_str())
            .collect();
        return Err(bad_request(format!(
            "\"{unknown}\" is not a role; use one of {}",
            known.join(", ")
        )));
    }
    let roles = roles.map(|mut roles| {
        let mut seen = HashSet::new();
        roles.retain(|r| seen.insert(r.clone()));
        roles
    });
    let (party_id, _) = record_id(state, user_id, party_id).await?;
    let linked = state
        .db
        .link_document_party(user_id, document_id, party_id, roles.as_deref())
        .await
        .map_err(|e| internal("link the document", e))?;
    if !linked {
        return Err(ApiError::NotFound);
    }
    of_document(state, user_id, document_id).await
}

pub async fn unlink(
    state: &AppState,
    user_id: Uuid,
    document_id: Uuid,
    party_id: Uuid,
) -> Result<(), ApiError> {
    let (party_id, _) = record_id(state, user_id, party_id).await?;
    let removed = state
        .db
        .unlink_document_party(user_id, document_id, party_id)
        .await;
    match removed.map_err(|e| internal("unlink the document", e))? {
        true => Ok(()),
        false => Err(ApiError::NotFound),
    }
}

/// Makes `other` part of `id`.
pub async fn merge(
    state: &AppState,
    user_id: Uuid,
    id: Uuid,
    other: Uuid,
) -> Result<PartyRecord, ApiError> {
    let ((id, kind), (other, other_kind)) = (
        record_id(state, user_id, id).await?,
        record_id(state, user_id, other).await?,
    );
    if id == other {
        return Err(bad_request("The two are already one record"));
    }
    if kind != other_kind {
        return Err(bad_request(
            "A person and an organisation cannot be merged; relate them instead",
        ));
    }
    let merged = state.db.merge_parties(user_id, id, other).await;
    if !merged.map_err(|e| internal("merge the records", e))? {
        return Err(ApiError::NotFound);
    }
    changed(state, user_id, id).await?;
    load(state, user_id, id, false).await
}

/// Undoes a merge: `id` is the record that was merged into another.
pub async fn separate(state: &AppState, user_id: Uuid, id: Uuid) -> Result<PartyRecord, ApiError> {
    let failed = |e| internal("separate the records", e);
    let into = record_id(state, user_id, id).await?.0;
    if !state.db.separate_party(user_id, id).await.map_err(failed)? {
        return Err(bad_request("The record is not merged into another"));
    }
    for id in [into, id] {
        changed(state, user_id, id).await?;
    }
    load(state, user_id, id, false).await
}

pub async fn mark_distinct(
    state: &AppState,
    user_id: Uuid,
    a: Uuid,
    b: Uuid,
) -> Result<(), ApiError> {
    let marked = state.db.mark_parties_distinct(user_id, a, b).await;
    match marked.map_err(|e| internal("tell the records apart", e))? {
        true => Ok(()),
        false => Err(ApiError::NotFound),
    }
}

/// Names without a record, proposed facts and look-alikes, all waiting for the user.
pub async fn review(
    state: &AppState,
    user_id: Uuid,
    kind: Option<PartyKind>,
    reveal: bool,
) -> Result<PartyReview, ApiError> {
    let db = &state.db;
    let ((mentions, mention_total), (proposals, proposal_total), duplicates) = tokio::try_join!(
        db.unsettled_names(user_id, None, kind, MAX_REVIEW),
        db.proposed_facts(user_id, kind, MAX_REVIEW),
        db.duplicate_parties(user_id, kind, MAX_REVIEW),
    )
    .map_err(|e| internal("load the review queue", e))?;
    Ok(PartyReview {
        mentions: mentions.into_iter().map(|m| concealed(m, reveal)).collect(),
        mention_total,
        proposals: proposals
            .into_iter()
            .map(|f| shown(f, reveal, None))
            .collect(),
        proposal_total,
        duplicates: duplicates
            .into_iter()
            .map(|pair| DuplicatePair {
                reason: number_shown(pair.first.kind, pair.reason, reveal || !pair.is_number),
                ..pair
            })
            .collect(),
    })
}

/// Decides what a name found in documents stands for. Returns the record, unless it is ignored.
pub async fn settle(
    state: &AppState,
    user_id: Uuid,
    decision: SettleMention,
) -> Result<Option<PartyRecord>, ApiError> {
    let failed = |e| internal("settle the name", e);
    let SettleMention {
        kind,
        name,
        action,
        party_id,
    } = decision;
    let name = party_name(&name)?;
    let id = match (action, party_id) {
        (MentionAction::Ignore, _) => None,
        (MentionAction::Create, _) => {
            let created = state.db.create_party(user_id, kind, &name, &[]).await;
            Some(created.map_err(failed)?)
        }
        (MentionAction::Link, Some(id)) => {
            let (id, other) = record_id(state, user_id, id).await?;
            if other != kind {
                return Err(bad_request(format!(
                    "The name was found as a {}, the record is a {}",
                    kind.as_str(),
                    other.as_str()
                )));
            }
            Some(id)
        }
        (MentionAction::Link, None) => return Err(bad_request("Say which record: party_id")),
    };
    let settled = state.db.settle_name(user_id, kind, &name, id).await;
    settled.map_err(failed)?;
    let Some(id) = id else { return Ok(None) };
    changed(state, user_id, id).await?;
    load(state, user_id, id, false).await.map(Some)
}

/// Accepts or rejects proposed facts; returns how many were still waiting.
pub async fn decide(
    state: &AppState,
    user_id: Uuid,
    fact_ids: &[Uuid],
    accept: bool,
) -> Result<u64, ApiError> {
    let failed = |e| internal("decide the facts", e);
    if fact_ids.len() > MAX_BULK_IDS {
        return Err(bad_request(format!(
            "At most {MAX_BULK_IDS} facts at a time"
        )));
    }
    let single: Vec<String> = catalogue::catalogue()
        .fields
        .iter()
        .filter(|f| !f.many)
        .map(|f| format!("{} {}", f.kind.as_str(), f.key))
        .collect();
    let decided = state
        .db
        .decide_party_facts(user_id, fact_ids, accept, &single)
        .await
        .map_err(failed)?;
    if accept {
        let mut parties = HashSet::new();
        for id in fact_ids {
            let fact = state.db.party_fact(user_id, *id).await.map_err(failed)?;
            parties.extend(fact.map(|f| f.party_id));
        }
        for id in parties {
            changed(state, user_id, id).await?;
        }
    }
    Ok(decided)
}

pub async fn upcoming(
    state: &AppState,
    user_id: Uuid,
    kind: Option<PartyKind>,
    days: Option<u32>,
) -> Result<Vec<UpcomingDate>, ApiError> {
    let facts = state.db.all_party_facts(user_id).await;
    let mut facts = facts.map_err(|e| internal("load the dates", e))?;
    facts.retain(|f| kind.is_none_or(|k| k.as_str() == f.party_kind));
    let days = days.unwrap_or(60).min(MAX_DAYS_AHEAD);
    Ok(life::upcoming(&facts, Local::now().date_naive(), days))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Vcard,
    Csv,
}

/// Every record as an address book. Secret fields are left out unless `reveal`.
pub async fn export(
    state: &AppState,
    user_id: Uuid,
    format: Format,
    kind: Option<PartyKind>,
    reveal: bool,
) -> Result<String, ApiError> {
    let failed = |e: anyhow::Error| internal("export the records", e);
    let secret = |f: &StoredFact| {
        catalogue::field(kind_of(&f.party_kind), &f.field).is_some_and(|field| field.secret)
    };
    let mut facts = state.db.all_party_facts(user_id).await.map_err(failed)?;
    facts.retain(|f| reveal || !secret(f));
    let mut by_party: HashMap<Uuid, Vec<StoredFact>> = HashMap::new();
    for fact in facts {
        by_party.entry(fact.party_id).or_default().push(fact);
    }
    let mut parties = Vec::new();
    loop {
        let offset = parties.len() as i64;
        let page = state
            .db
            .list_parties(user_id, kind, None, &[], PartyOrder::Name, 200, offset)
            .await
            .map_err(failed)?
            .0;
        if page.is_empty() {
            break;
        }
        parties.extend(page);
    }
    let records: Vec<Exported> = parties
        .into_iter()
        .map(|p| Exported {
            facts: by_party.get(&p.id).map_or(&[], Vec::as_slice),
            party: PartyRef {
                id: p.id,
                kind: kind_of(&p.kind),
                name: p.name,
            },
        })
        .collect();
    match format {
        Format::Vcard => Ok(exchange::write_vcards(&records)),
        Format::Csv => exchange::write_csv(&records).map_err(|e| internal("export the records", e)),
    }
}

/// Adds the entries of an address book. An entry goes to the record that shares an official number
/// with it, or a phone or email and a name that can be the same one's, or else to the only one of
/// its name. Nothing already recorded is changed: what an entry says otherwise is reported.
pub async fn import(
    state: &AppState,
    user_id: Uuid,
    text: &str,
) -> Result<ImportOutcome, ApiError> {
    let vcard = text
        .trim_start_matches('\u{feff}')
        .trim_start()
        .get(..11)
        .is_some_and(|start| start.eq_ignore_ascii_case("BEGIN:VCARD"));
    let entries = if vcard {
        exchange::read_vcards(text)
    } else {
        exchange::read_csv(text).map_err(bad_request)?
    };
    if entries.is_empty() {
        return Err(bad_request("The file has no entries with a name"));
    }
    if entries.len() > MAX_IMPORT {
        return Err(bad_request(format!(
            "At most {MAX_IMPORT} entries at a time"
        )));
    }
    let mut outcome = ImportOutcome::default();
    let mut touched = HashSet::new();
    for entry in entries {
        let label = entry.name.clone();
        match import_entry(state, user_id, entry, &mut outcome).await {
            Ok(id) => {
                touched.insert(id);
            }
            Err(ApiError::BadRequest { message }) => {
                outcome.skipped.push(format!("{label}: {message}"));
            }
            Err(e) => return Err(e),
        }
    }
    for id in touched {
        changed(state, user_id, id).await?;
    }
    Ok(outcome)
}

/// The record an entry of an address book is about, when exactly one can be.
async fn whose_entry(
    state: &AppState,
    user_id: Uuid,
    kind: PartyKind,
    name: &str,
    facts: &[NewFact],
) -> anyhow::Result<Option<Uuid>> {
    let db = &state.db;
    let marks = |is_mark: fn(&Field) -> bool| -> Vec<String> {
        facts
            .iter()
            .filter(|f| catalogue::field(kind, &f.field).is_some_and(is_mark))
            .filter_map(|f| f.norm.clone())
            .filter(|n| n.len() >= 6)
            .collect()
    };
    let numbers = marks(|field| field.shape == FieldShape::Id && field.key != "bank_account");
    if let [id] = db.parties_with_numbers(user_id, kind, &numbers).await?[..] {
        return Ok(Some(id));
    }
    // Families and offices share a phone or an account: the name has to fit too.
    let contacts = marks(|field| matches!(field.key.as_str(), "phone" | "email" | "bank_account"));
    let mut fitting = Vec::new();
    for id in db.parties_with_numbers(user_id, kind, &contacts).await? {
        let names = db.party_names(id).await?;
        if names.iter().any(|n| could_be_one(kind, n, name)) {
            fitting.push(id);
        }
    }
    if fitting.is_empty() {
        fitting = db.parties_named(user_id, kind, name).await?;
    }
    let [id] = fitting[..] else {
        return Ok(None);
    };
    let known = db.party_facts(id).await?;
    let contradicted = facts.iter().any(|f| {
        let telling = matches!(f.field.as_str(), "birth.date" | "id.national" | "id.tax");
        telling && only_value(kind, &f.field, &known).is_some_and(|k| differs(k, f))
    });
    Ok(Some(id).filter(|_| !contradicted))
}

/// What a record says in a field that takes one value.
fn only_value<'k>(kind: PartyKind, field: &str, known: &'k [StoredFact]) -> Option<&'k StoredFact> {
    let many = catalogue::field(kind, field).is_some_and(|field| field.many);
    known
        .iter()
        .find(|k| !many && k.field == field && k.status == "accepted")
}

/// Whether a new fact says something else than a recorded one: another value, or a day the
/// recorded one cannot mean.
fn differs(known: &StoredFact, new: &NewFact) -> bool {
    let dates = known.start_text.as_deref().zip(new.start.as_deref());
    if dates.is_some_and(|(a, b)| other_day(a, b)) {
        return true;
    }
    let (recorded, value) = match &new.norm {
        Some(norm) => (known.norm.clone(), norm.clone()),
        None => (plain_words(&known.value), plain_words(&new.value)),
    };
    let related = known.related_name.as_deref().map(plain_words);
    !value.is_empty() && value != recorded && related != Some(value)
}

/// Whether two dates cannot mean one day. Either may lack its year.
fn other_day(a: &str, b: &str) -> bool {
    let (x, y) = (dates::span(a), dates::span(b));
    let of_year = |text: &str, span: Span| {
        let day = span.day().or_else(|| dates::day_without_year(text))?;
        Some((day.month(), day.day()))
    };
    let ends_before = |a: Span, b: Span| a.max.zip(b.min).is_some_and(|(last, first)| last < first);
    of_year(a, x)
        .zip(of_year(b, y))
        .is_some_and(|(a, b)| a != b)
        || ends_before(x, y)
        || ends_before(y, x)
}

async fn import_entry(
    state: &AppState,
    user_id: Uuid,
    entry: Entry,
    outcome: &mut ImportOutcome,
) -> Result<Uuid, ApiError> {
    let failed = |e: anyhow::Error| internal("import an entry", e);
    let name = party_name(&entry.name)?;
    let mut facts = Vec::new();
    for input in entry.facts {
        let field = input.field.clone();
        match NewFact::read(entry.kind, input) {
            Ok(fact) => facts.push(NewFact {
                origin: Origin::Import,
                ..fact
            }),
            Err(why) => outcome.skipped.push(format!("{name}, {field}: {why}")),
        }
    }
    let db = &state.db;
    let existing = whose_entry(state, user_id, entry.kind, &name, &facts)
        .await
        .map_err(failed)?;
    let Some(id) = existing else {
        let id = db
            .create_party(user_id, entry.kind, &name, &facts)
            .await
            .map_err(failed)?;
        outcome.created += 1;
        outcome.facts_added += facts.len() as u32;
        return Ok(id);
    };
    let known = db.party_facts(id).await.map_err(failed)?;
    facts.retain(|f| {
        let Some(recorded) = only_value(entry.kind, &f.field, &known) else {
            return true;
        };
        if differs(recorded, f) {
            let field = &f.field;
            outcome.skipped.push(format!(
                "{name}, {field}: the record already has another value"
            ));
        }
        false
    });
    let alias = match entry.kind {
        PartyKind::Person => "name.alias",
        PartyKind::Organization => "name.trading",
    };
    let named = db.parties_named(user_id, entry.kind, &name).await;
    if !named.map_err(failed)?.contains(&id) {
        facts.push(NewFact {
            origin: Origin::Import,
            ..NewFact::text(alias, &name)
        });
    }
    outcome.facts_added += db
        .add_party_facts(user_id, id, &facts)
        .await
        .map_err(failed)?;
    outcome.updated += 1;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_masked_value_keeps_only_its_end() {
        assert_eq!(mask("001048000123"), "••••123");
        assert_eq!(mask("Nhóm A"), "••••");
        assert_eq!(mask(""), "");
    }

    #[test]
    fn names_are_one_line_without_stray_spaces() {
        assert_eq!(party_name("  Nguyễn \n Văn  An ").unwrap(), "Nguyễn Văn An");
        assert!(party_name(" ").is_err());
        assert!(party_name(&"a".repeat(301)).is_err());
    }
}
