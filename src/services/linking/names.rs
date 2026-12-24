//! Names where they are written: in the text of documents, in notes and in comments.

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use super::super::knowledge::{bad_request, internal};
use super::party;
use crate::{
    errors::ApiError,
    linking::{mentions as spoken, text::norm},
    models::{
        linking::{
            MentionPlace, MentionedIn, Mentions, NameInText, NamesInText, NetworkParty,
            ResolvedName, TextSpan,
        },
        parties::FactDocument,
    },
    parties::catalogue::{catalogue, PartyKind},
    utils::bounds::{check_text, clamp_page},
    AppState,
};

const MAX_NAMES: usize = 100;
const MAX_NAME_CHARS: usize = 300;

/// The names in a document's text, where they stand, and who each is.
pub async fn names_in_text(
    state: &AppState,
    user_id: Uuid,
    document_id: Uuid,
) -> Result<NamesInText, ApiError> {
    let failed = |e| internal("load the names in the document", e);
    let db = &state.db;
    let document = db.text_of_document(user_id, document_id).await;
    let (_, text) = document.map_err(failed)?.ok_or(ApiError::NotFound)?;
    let (found, pending) = db.names_found(user_id, document_id).await.map_err(failed)?;
    let ids: Vec<Uuid> = found.iter().filter_map(|n| n.party_id).collect();
    let parties = db.network_parties(user_id, &ids).await.map_err(failed)?;
    let why = found.iter().map(|n| n.why.as_ref()).collect();
    let likely = db.likely_parties(user_id, why).await.map_err(failed)?;

    let mut names: Vec<NameInText> = Vec::with_capacity(found.len());
    for (name, likely) in found.into_iter().zip(likely) {
        let party = name.party_id.and_then(|id| parties.get(&id));
        names.push(NameInText {
            kind: PartyKind::parse(&name.kind).unwrap_or(PartyKind::Person),
            name: name.name,
            // A tentative record only stands for the name.
            party: party.filter(|p| !p.tentative).cloned(),
            tentative_id: party.filter(|p| p.tentative).map(|p| p.id),
            settled_by: name.settled_by,
            likely,
            spans: Vec::new(),
        });
    }
    let listed: Vec<(PartyKind, String)> = names.iter().map(|n| (n.kind, n.name.clone())).collect();
    let places = tokio::task::spawn_blocking(move || {
        let listed: Vec<(PartyKind, &str)> = listed.iter().map(|(k, n)| (*k, n.as_str())).collect();
        spoken::spoken(&text, &listed)
    });
    for place in places
        .await
        .map_err(|e| internal("find the names in the document", e))?
    {
        names[place.name].spans.push(TextSpan {
            start: place.span.start as u32,
            end: place.span.end as u32,
        });
    }
    Ok(NamesInText { names, pending })
}

/// What names written as `[[Name]]` stand for: a record, or else a document.
pub async fn resolve(
    state: &AppState,
    user_id: Uuid,
    names: Vec<String>,
) -> Result<Vec<ResolvedName>, ApiError> {
    let failed = |e| internal("look up the names", e);
    if names.len() > MAX_NAMES || names.iter().any(|n| !check_text(n, MAX_NAME_CHARS)) {
        return Err(bad_request(format!(
            "At most {MAX_NAMES} names of {MAX_NAME_CHARS} characters at a time"
        )));
    }
    let known = state.db.load_known_names(user_id).await.map_err(failed)?;
    let records = |name: &str| {
        let kinds = [PartyKind::Person, PartyKind::Organization];
        let mut seen = HashSet::new();
        let found = kinds
            .iter()
            .flat_map(|kind| known.directory.named(*kind, name));
        let ids = found.map(|k| k.party);
        ids.filter(|id| seen.insert(*id)).collect::<Vec<Uuid>>()
    };
    let found: Vec<(String, Vec<Uuid>)> = names
        .into_iter()
        .map(|name| {
            let ids = records(&name);
            (name, ids)
        })
        .collect();
    let ids: Vec<Uuid> = found.iter().flat_map(|(_, ids)| ids.clone()).collect();
    let parties = state.db.network_parties(user_id, &ids).await;
    let parties = parties.map_err(failed)?;
    let unknown: Vec<String> = found
        .iter()
        .filter(|(name, ids)| ids.is_empty() && !name.trim().is_empty())
        .map(|(name, _)| name.clone())
        .collect();
    let mut documents: HashMap<String, FactDocument> = if unknown.is_empty() {
        HashMap::new()
    } else {
        let named = state.db.documents_named(user_id, &unknown).await;
        named.map_err(failed)?.into_iter().collect()
    };
    Ok(found
        .into_iter()
        .map(|(name, ids)| {
            let mut records: Vec<NetworkParty> = ids
                .iter()
                .filter_map(|id| parties.get(id).cloned())
                .collect();
            let party = if records.len() == 1 {
                records.pop()
            } else {
                None
            };
            ResolvedName {
                document: documents.remove(&name),
                party,
                candidates: records,
                name,
            }
        })
        .collect())
}

/// Where a record is named: in what the user wrote, and in documents.
pub async fn mentions(
    state: &AppState,
    user_id: Uuid,
    id: Uuid,
    limit: Option<i64>,
    offset: Option<i64>,
) -> Result<Mentions, ApiError> {
    let failed = |e| internal("look up where the record is named", e);
    let db = &state.db;
    let (limit, offset) = clamp_page(limit, offset, 50, 200);
    let party = party(state, user_id, id).await?;
    let mut mentions = Vec::new();
    if offset == 0 && !party.tentative {
        mentions = written_mentions(state, user_id, &party).await?;
    }
    let documents = db.documents_naming(user_id, party.id, limit, offset).await;
    let (documents, document_total) = documents.map_err(failed)?;
    mentions.extend(documents.into_iter().map(|d| MentionedIn {
        place: MentionPlace::Text,
        document: Some(FactDocument {
            id: d.id,
            name: d.name,
        }),
        party: None,
        quote: d.quote,
        date: d.date,
    }));
    Ok(Mentions {
        mentions,
        document_total,
    })
}

/// Comments and notes that name a record.
async fn written_mentions(
    state: &AppState,
    user_id: Uuid,
    party: &NetworkParty,
) -> Result<Vec<MentionedIn>, ApiError> {
    let failed = |e| internal("look up where the record is named", e);
    let db = &state.db;
    let names = db.party_names(party.id).await.map_err(failed)?;
    let mut norms: Vec<String> = names.iter().map(|n| norm(n)).collect();
    norms.sort();
    norms.dedup();
    // What a secret field says is not shown by the way.
    let secret = catalogue().fields.iter().filter(|f| f.secret);
    let secret: Vec<&str> = secret.map(|f| f.key.as_str()).collect();
    let written = db.texts_naming(user_id, &norms, &secret).await;
    let written = written.map_err(failed)?;
    let ids: Vec<Uuid> = written.iter().filter_map(|w| w.party_id).collect();
    let parties = db.network_parties(user_id, &ids).await.map_err(failed)?;
    let names: Vec<(PartyKind, &str)> = names.iter().map(|n| (party.kind, n.as_str())).collect();
    let read = |w: crate::db::linking::WrittenText| {
        Some(MentionedIn {
            quote: Some(spoken::quoted(&w.content, &names)?),
            place: match w.place.as_str() {
                "comment" => MentionPlace::Comment,
                "document_note" => MentionPlace::DocumentNote,
                _ => MentionPlace::RecordNote,
            },
            document: w
                .document_id
                .zip(w.document_name)
                .map(|(id, name)| FactDocument { id, name }),
            party: w.party_id.and_then(|id| parties.get(&id).cloned()),
            date: Some(w.day),
        })
    };
    Ok(written.into_iter().filter_map(read).collect())
}
