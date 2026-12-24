//! Rules for people and organisations, shared by the REST routes and the MCP tools.

mod accounts;
mod address_book;

pub use accounts::{accounts_opened_with, recognise, services};
pub use address_book::{export, import, Format};

use std::collections::{HashMap, HashSet};

use chrono::Local;
use uuid::Uuid;

use super::knowledge::{bad_request, internal};
use crate::{
    db::parties::{LookAlike, StoredFact},
    errors::ApiError,
    models::{
        parties::{
            DocumentParties, DocumentParty, DuplicatePair, FactDocument, FactInput,
            IncomingRelation, Mention, MentionAction, PartyDocument, PartyDocumentPage, PartyFact,
            PartyListQuery, PartyPage, PartyRecord, PartyReview, SettleMention, UpcomingDate,
        },
        party_accounts::{AccountDetails, AccountLogin, Login},
    },
    parties::{
        catalogue::{self, FieldShape, PartyKind},
        facts::{NewFact, Refusal},
        identifiers, life, links,
        privacy::{exposure, mask, number_shown, Exposure},
        recognise as lines, services as known_services,
    },
    utils::bounds::{check_text, clamp_page, MAX_BULK_IDS},
    AppState,
};

const MAX_NAME_CHARS: usize = 300;
/// Names, proposals and pairs shown at once in the review queue.
const MAX_REVIEW: i64 = 100;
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
            let mut forms = vec![
                plain.flat_map(char::to_uppercase).collect(),
                identifiers::phone(q),
                q.to_lowercase(),
            ];
            // A pasted link finds whose account it is.
            forms.extend(lines::linked_account(q).map(|(_, identity)| identity.norm));
            forms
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
    let (incoming, hidden_incoming) = seen_from_here(incoming, reveal);
    let warnings = warnings(kind, &facts);
    let mut logins = logins_of(state, &facts).await?;
    Ok(PartyRecord {
        id: header.id,
        kind,
        name: header.name,
        life: life::life(&facts, Local::now().date_naive()),
        facts: facts
            .into_iter()
            .map(|f| {
                let warning = warnings.get(&f.id).copied();
                let logins = logins.remove(&f.id).unwrap_or_default();
                shown(f, reveal, warning, logins)
            })
            .collect(),
        incoming,
        hidden_incoming,
        merged,
        document_count: header.document_count,
        off_diagram: header.off_diagram,
        is_self: header.is_self,
        created_at: header.created_at,
        updated_at: header.updated_at,
    })
}

/// Relations of others that point to a record, and how many more there are that the others keep
/// hidden: the page of a temple must not tell whose faith it is.
fn seen_from_here(relations: Vec<StoredFact>, reveal: bool) -> (Vec<IncomingRelation>, u32) {
    let mut hidden = 0;
    let mut seen = Vec::new();
    for f in relations {
        let party = f.party();
        let field = catalogue::field(party.kind, &f.field);
        let Some(label) = field.and_then(|field| field.inverse.clone()) else {
            continue;
        };
        if !reveal && !exposure(party.kind, &f.field, f.service.as_deref()).is_open() {
            hidden += 1;
            continue;
        }
        seen.push(IncomingRelation {
            fact_id: f.id,
            field: f.field,
            party,
            label,
            value: f.value,
            start: f.start_text,
            end: f.end_text,
        });
    }
    (seen, hidden)
}

async fn logins_of(
    state: &AppState,
    facts: &[StoredFact],
) -> Result<HashMap<Uuid, Vec<AccountLogin>>, ApiError> {
    let accounts = facts.iter().filter(|f| f.details.is_some());
    let ids: Vec<Uuid> = accounts.map(|f| f.id).collect();
    let logins = state.db.account_logins(&ids).await;
    logins.map_err(|e| internal("load what the accounts are opened with", e))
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
                _ => {
                    let service = known_services::service(f.service.as_deref()?)?;
                    let identity = service.identify(&f.value)?;
                    (!service.fits(&identity)).then_some("account_format")
                }
            };
            Some((f.id, problem?))
        })
        .collect()
}

fn shown(
    f: StoredFact,
    reveal: bool,
    warning: Option<&'static str>,
    logins: Vec<AccountLogin>,
) -> PartyFact {
    let party = f.party();
    let exposure = match reveal {
        true => Exposure::Open,
        false => exposure(party.kind, &f.field, f.service.as_deref()),
    };
    let masked = !exposure.is_open();
    let hide = |v: Option<String>| v.map(|v| if masked { mask(&v) } else { v });
    // The document's words hold the value too.
    let open = |v: Option<String>| v.filter(|_| !masked);
    let named = |v: Option<String>| v.filter(|_| exposure != Exposure::Discreet);
    let service = f.service.as_deref().and_then(known_services::service);
    let identity = service.and_then(|s| s.identify(&f.value));
    let details = f.details.as_ref().map(|d| d.0.clone());
    let url = details.as_ref().and_then(|details| {
        let built = service
            .zip(identity.as_ref())
            .and_then(|(s, i)| s.address(i));
        let said = || links::web(&f.value).or_else(|| links::web(details.link.as_deref()?));
        built.or_else(|| said().map(String::from))
    });
    // Whether a hidden account is still in use gives nothing away.
    let details = details.map(|d| match masked {
        true => AccountDetails {
            state: d.state,
            ..AccountDetails::default()
        },
        false => d,
    });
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
        issuer: named(f.issuer),
        note: open(f.note),
        document: f
            .document_id
            .zip(f.document_name)
            .map(|(id, name)| FactDocument { id, name }),
        quote: open(f.quote),
        service: named(f.service),
        identifier: hide(identity.map(|i| i.text)),
        url: open(url),
        details: details.filter(|d| *d != AccountDetails::default()),
        logins: if masked { Vec::new() } else { logins },
        origin: f.origin,
        status: f.status,
        masked,
        warning: warning.map(Into::into),
        created_at: f.created_at,
        updated_at: f.updated_at,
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
    let fact = NewFact::read(kind, input).map_err(refused)?;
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
    let contacts: Vec<Uuid> = fact.logins.iter().map(|l| l.fact_id).collect();
    let known = state.db.owns_contacts(user_id, &contacts).await;
    if !known.map_err(|e| internal("check the fact", e))? {
        return Err(bad_request(
            "A login is not one of your recorded phone numbers or emails",
        ));
    }
    Ok(fact)
}

fn refused(why: Refusal) -> ApiError {
    match why {
        Refusal::Invalid(message) => bad_request(message),
        Refusal::Secret { .. } => ApiError::SecretRefused {
            message: why.to_string(),
        },
    }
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

/// Changes a fact by a merge patch of [`FactInput`]: absent members stay, null clears one, and so
/// for the members of its details.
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
    let logins = logins_of(state, std::slice::from_ref(&stored)).await?;
    let logins = logins.into_values().flatten().map(|l| Login {
        fact_id: l.fact_id,
        role: l.role,
    });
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
        service: stored.service,
        details: stored.details.map(|d| d.0),
        logins: Some(logins.collect()),
    };
    let merged = serde_json::to_value(current).map_err(|e| internal("save the fact", e))?;
    let merged = patched(party.kind, merged, patch);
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

fn patched(
    kind: PartyKind,
    mut fact: serde_json::Value,
    mut patch: serde_json::Map<String, serde_json::Value>,
) -> serde_json::Value {
    let field = patch.get("field").unwrap_or(&fact["field"]).as_str();
    let field = field.and_then(|key| catalogue::field(kind, key));
    if field.is_none_or(|f| f.shape != FieldShape::Account) {
        // What was an account may become something else.
        for member in ["service", "details", "logins"] {
            fact[member] = serde_json::Value::Null;
        }
    } else if !patch.contains_key("service") {
        // A link or payment code pasted over the old value may be of another service.
        let value = patch.get("value").and_then(|v| v.as_str());
        if let Some(service) = value.and_then(lines::linked_service) {
            patch.insert("service".into(), service.key.clone().into());
        }
    }
    for (member, change) in patch {
        match (&mut fact[&member], change) {
            (serde_json::Value::Object(details), serde_json::Value::Object(changes)) => {
                details.extend(changes);
            }
            (member, change) => *member = change,
        }
    }
    fact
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
    let documents = documents.map_err(failed)?.into_iter();
    let kind = kind_of(&header.kind);
    Ok(PartyDocumentPage {
        documents: documents
            .map(|d| PartyDocument {
                reason: d.reason.map(|why| number_shown(kind, why, false)),
                ..d
            })
            .collect(),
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
    let suggested = db.suggested_parties(user_id, document_id).await;
    let parties = parties.map_err(failed)?.into_iter();
    let unsettled = unsettled.map_err(failed)?.0.into_iter();
    Ok(DocumentParties {
        parties: parties
            .map(|p| DocumentParty {
                reason: p.reason.map(|why| number_shown(p.party.kind, why, false)),
                ..p
            })
            .collect(),
        suggested: suggested.map_err(failed)?,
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
            .map(|f| shown(f, reveal, None, Vec::new()))
            .collect(),
        proposal_total,
        duplicates: duplicates
            .into_iter()
            .map(|alike| shared(alike, reveal))
            .collect(),
    })
}

/// A pair of look-alikes, with what they share hidden where the records hide it.
fn shared(
    LookAlike {
        pair,
        field,
        service,
    }: LookAlike,
    reveal: bool,
) -> DuplicatePair {
    let kind = pair.first.kind;
    let field = field.as_deref().filter(|_| !reveal);
    let hidden = field.is_some_and(|f| !exposure(kind, f, service.as_deref()).is_open());
    let is_number = field
        .and_then(|f| catalogue::field(kind, f))
        .is_some_and(|f| f.shape == FieldShape::Id);
    DuplicatePair {
        reason: match hidden {
            true => mask(&pair.reason),
            false => number_shown(kind, pair.reason, !is_number),
        },
        ..pair
    }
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
            let confirmed = state.db.confirm_name(user_id, kind, &name).await;
            if let Some(id) = confirmed.map_err(failed)? {
                changed(state, user_id, id).await?;
                return load(state, user_id, id, false).await.map(Some);
            }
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
    if accept {
        let grounded = state.db.ground_proposals(user_id, fact_ids).await;
        grounded.map_err(failed)?;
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
            parties.extend(fact.iter().map(|f| f.party_id));
            parties.extend(fact.and_then(|f| f.related_id));
        }
        for id in parties {
            changed(state, user_id, id).await?;
        }
    } else {
        let dropped = state.db.drop_rejected(user_id, fact_ids).await;
        dropped.map_err(failed)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_one_line_without_stray_spaces() {
        assert_eq!(party_name("  Nguyễn \n Văn  An ").unwrap(), "Nguyễn Văn An");
        assert!(party_name(" ").is_err());
        assert!(party_name(&"a".repeat(301)).is_err());
    }

    #[test]
    fn a_change_reaches_into_the_details() {
        let stored = serde_json::json!({
            "field": "messaging", "service": "zalo", "value": "0900000001", "details": { "holder": "An", "state": "active" }
        });
        let change = |patch: serde_json::Value| {
            let patch = patch.as_object().unwrap().clone();
            patched(PartyKind::Person, stored.clone(), patch)
        };
        let changed = change(serde_json::json!({ "details": { "state": "closed" } }));
        assert_eq!(
            changed["details"],
            serde_json::json!({ "holder": "An", "state": "closed" })
        );
        assert_eq!(
            change(serde_json::json!({ "details": null }))["details"],
            serde_json::Value::Null
        );
        // The service follows a link, and stays with a plain number.
        let link = "https://www.facebook.com/an.nguyen";
        assert_eq!(
            change(serde_json::json!({ "value": link }))["service"],
            "facebook"
        );
        assert_eq!(
            change(serde_json::json!({ "value": "0900000002" }))["service"],
            "zalo"
        );
        // A website has no service, whatever it links to.
        let website = change(serde_json::json!({ "field": "website", "value": link }));
        assert_eq!(website["service"], serde_json::Value::Null);
        assert_eq!(website["details"], serde_json::Value::Null);
    }
}
