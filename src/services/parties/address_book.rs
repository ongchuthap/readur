//! Records written as an address book, and address books read into records.

use std::collections::{HashMap, HashSet};

use chrono::Datelike;
use uuid::Uuid;

use super::{changed, kind_of, party_name};
use crate::{
    db::parties::StoredFact,
    errors::ApiError,
    models::parties::{ImportOutcome, PartyOrder, PartyRef},
    parties::{
        accounts::tells_holder,
        catalogue::{self, Field, FieldShape, PartyKind},
        dates::{self, Span},
        exchange::{self, Entry, Exported},
        facts::{NewFact, Origin},
        matching::could_be_one,
        privacy::exposure,
        services,
    },
    services::knowledge::{bad_request, internal},
    utils::accents::plain_words,
    AppState,
};

const MAX_IMPORT: usize = 5000;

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
    let open =
        |f: &StoredFact| exposure(kind_of(&f.party_kind), &f.field, f.service.as_deref()).is_open();
    let mut facts = state.db.all_party_facts(user_id).await.map_err(failed)?;
    facts.retain(|f| reveal || open(f));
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
    if exchange::is_password_file(text) {
        return Err(ApiError::PasswordFileRefused {
            message: "This is an export of a password manager. Nothing was read from it: \
                      passwords are never stored here"
                .into(),
        });
    }
    let start = text.trim_start_matches('\u{feff}').trim_start();
    let vcard = start
        .get(..11)
        .is_some_and(|s| s.eq_ignore_ascii_case("BEGIN:VCARD"));
    let entries = if vcard {
        exchange::read_vcards(text)
    } else if start.starts_with('{') {
        exchange::read_telegram(start).map_err(bad_request)?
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
    let numbers = marks(|field| field.shape == FieldShape::Id);
    if let [id] = db.parties_with_numbers(user_id, kind, &numbers).await?[..] {
        return Ok(Some(id));
    }
    // Families and offices share a phone or an account: the name has to fit too.
    let contacts = marks(|field| matches!(field.key.as_str(), "phone" | "email"));
    let accounts: Vec<(Option<String>, String)> = facts
        .iter()
        .filter(|f| f.details.is_some())
        .filter(|f| {
            let service = f.service.as_deref().and_then(services::service);
            tells_holder(&f.field, service, &f.value)
        })
        .filter_map(|f| Some((f.service.clone(), f.norm.clone()?)))
        .collect();
    let mut sharing = db.parties_with_numbers(user_id, kind, &contacts).await?;
    sharing.extend(db.parties_with_accounts(user_id, kind, &accounts).await?);
    sharing.sort_unstable();
    sharing.dedup();
    let mut fitting = Vec::new();
    for id in sharing {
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
