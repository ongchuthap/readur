//! `/api/parties`: people and organisations, and the documents they appear in.

use std::sync::Arc;

use axum::{
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Json, Response},
    routing::{delete, get, patch, post, put},
    Router,
};
use serde::Deserialize;
use utoipa::IntoParams;
use uuid::Uuid;

use crate::{
    auth::AuthUser,
    errors::ApiError,
    models::{
        parties::{
            CreateParty, DatesQuery, DecideFacts, DocumentParties, FactInput, ImportOutcome,
            LinkParty, OtherParty, PartyDocumentPage, PartyListQuery, PartyPage, PartyPageQuery,
            PartyRecord, PartyReview, RenameParty, RevealQuery, ReviewQuery, SettleMention,
            UpcomingDate,
        },
        party_accounts::{DependentAccounts, RecogniseText, ServicesQuery},
    },
    parties::{
        catalogue::{self, PartyCatalogue, PartyKind},
        recognise::Recognised,
        services::AccountServices,
    },
    services::{
        knowledge::bad_request,
        parties::{self as service, Format},
    },
    AppState,
};

/// Largest address book read, photos included.
const MAX_IMPORT_BYTES: usize = 32 * 1024 * 1024;

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/", get(list_parties).post(create_party))
        .route("/catalogue", get(get_party_catalogue))
        .route("/dates", get(list_party_dates))
        .route("/review", get(get_party_review))
        .route("/mentions", post(settle_party_mention))
        .route("/export", get(export_parties))
        .route(
            "/import",
            post(import_parties).layer(DefaultBodyLimit::max(MAX_IMPORT_BYTES)),
        )
        .route("/facts/decide", post(decide_party_facts))
        .route("/facts/{fact_id}", patch(update_party_fact))
        .route("/facts/{fact_id}", delete(delete_party_fact))
        .route("/facts/{fact_id}/accounts", get(list_contact_accounts))
        .route("/services", get(list_account_services))
        .route("/recognise", post(recognise_account))
        .route("/documents/{document_id}", get(get_document_parties))
        .route("/documents/{document_id}/{id}", put(link_document_party))
        .route(
            "/documents/{document_id}/{id}",
            delete(unlink_document_party),
        )
        .route("/{id}", get(get_party))
        .route("/{id}", patch(rename_party))
        .route("/{id}", delete(delete_party))
        .route("/{id}/documents", get(list_party_documents))
        .route("/{id}/facts", post(add_party_fact))
        .route("/{id}/merge", post(merge_party))
        .route("/{id}/separate", post(separate_party))
        .route("/{id}/distinct", post(mark_party_distinct))
        .merge(super::linking::router())
}

#[utoipa::path(get, path = "/api/parties", tag = "parties", security(("bearer_auth" = [])),
    params(PartyListQuery),
    responses((status = 200, description = "People and organisations by name", body = PartyPage)))]
pub async fn list_parties(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Query(query): Query<PartyListQuery>,
) -> Result<Json<PartyPage>, ApiError> {
    service::list(&state, auth.user.id, query).await.map(Json)
}

#[utoipa::path(post, path = "/api/parties", tag = "parties", security(("bearer_auth" = [])),
    request_body = CreateParty,
    responses((status = 201, description = "Record created, and linked to the documents that print its numbers", body = PartyRecord),
              (status = 400, description = "Invalid name or fact, or a fact that holds a password or other secret (SECRET_REFUSED)")))]
pub async fn create_party(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(body): Json<CreateParty>,
) -> Result<(StatusCode, Json<PartyRecord>), ApiError> {
    let record = service::create(&state, auth.user.id, body.kind, &body.name, body.facts).await?;
    Ok((StatusCode::CREATED, Json(record)))
}

#[utoipa::path(get, path = "/api/parties/catalogue", tag = "parties", security(("bearer_auth" = [])),
    responses((status = 200, description = "Every field of a person and an organisation, and the roles a party can have in a document", body = PartyCatalogue)))]
pub async fn get_party_catalogue(_auth: AuthUser) -> Json<&'static PartyCatalogue> {
    Json(catalogue::catalogue())
}

#[utoipa::path(get, path = "/api/parties/services", tag = "parties", security(("bearer_auth" = [])),
    params(ServicesQuery),
    responses((status = 200, description = "The services accounts can be with, their categories, and the kinds of identifiers", body = AccountServices)))]
pub async fn list_account_services(
    _auth: AuthUser,
    Query(query): Query<ServicesQuery>,
) -> Json<AccountServices> {
    Json(service::services(query.query.as_deref()))
}

#[utoipa::path(post, path = "/api/parties/recognise", tag = "parties", security(("bearer_auth" = [])),
    request_body = RecogniseText,
    responses((status = 200, description = "The service and account in a link, payment code or line. Nothing is stored and no link is opened", body = Recognised),
              (status = 400, description = "Too long, or it holds a password or other secret (SECRET_REFUSED)")))]
pub async fn recognise_account(
    _auth: AuthUser,
    Json(body): Json<RecogniseText>,
) -> Result<Json<Recognised>, ApiError> {
    service::recognise(&body.text).map(Json)
}

#[utoipa::path(get, path = "/api/parties/facts/{fact_id}/accounts", tag = "parties", security(("bearer_auth" = [])),
    params(("fact_id" = Uuid, Path, description = "ID of a phone or email fact"), RevealQuery),
    responses((status = 200, description = "The accounts that are opened with the phone number or email, or known by it", body = DependentAccounts),
              (status = 400, description = "The fact is not a phone number or email"),
              (status = 404, description = "Fact not found")))]
pub async fn list_contact_accounts(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(fact_id): Path<Uuid>,
    Query(query): Query<RevealQuery>,
) -> Result<Json<DependentAccounts>, ApiError> {
    let found = service::accounts_opened_with(&state, auth.user.id, fact_id, query.reveal).await;
    found.map(Json)
}

#[utoipa::path(get, path = "/api/parties/dates", tag = "parties", security(("bearer_auth" = [])),
    params(DatesQuery),
    responses((status = 200, description = "Birthdays, death anniversaries (by the lunar calendar), other anniversaries and expiring papers, soonest first", body = Vec<UpcomingDate>)))]
pub async fn list_party_dates(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Query(query): Query<DatesQuery>,
) -> Result<Json<Vec<UpcomingDate>>, ApiError> {
    let dates = service::upcoming(&state, auth.user.id, query.kind, query.days).await;
    dates.map(Json)
}

#[utoipa::path(get, path = "/api/parties/review", tag = "parties", security(("bearer_auth" = [])),
    params(ReviewQuery),
    responses((status = 200, description = "Names in documents without a record, facts proposed by analysis, and records that look alike", body = PartyReview)))]
pub async fn get_party_review(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Query(query): Query<ReviewQuery>,
) -> Result<Json<PartyReview>, ApiError> {
    let review = service::review(&state, auth.user.id, query.kind, query.reveal).await;
    review.map(Json)
}

#[utoipa::path(post, path = "/api/parties/mentions", tag = "parties", security(("bearer_auth" = [])),
    request_body = SettleMention,
    responses((status = 200, description = "The record the name now stands for in every document, or null when it is ignored", body = Option<PartyRecord>),
              (status = 400, description = "Invalid name, or a record of the other kind"),
              (status = 404, description = "Record not found")))]
pub async fn settle_party_mention(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(body): Json<SettleMention>,
) -> Result<Json<Option<PartyRecord>>, ApiError> {
    let record = service::settle(&state, auth.user.id, body).await;
    record.map(Json)
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ExportQuery {
    /// vcard or csv
    pub format: String,
    pub kind: Option<PartyKind>,
    /// Include secret fields.
    #[serde(default)]
    pub reveal: bool,
}

#[utoipa::path(get, path = "/api/parties/export", tag = "parties", security(("bearer_auth" = [])),
    params(ExportQuery),
    responses((status = 200, description = "The records as an address book", content_type = "text/plain"),
              (status = 400, description = "Unknown format")))]
pub async fn export_parties(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Query(query): Query<ExportQuery>,
) -> Result<Response, ApiError> {
    let (format, content_type, extension) = match query.format.as_str() {
        "vcard" => (Format::Vcard, "text/vcard; charset=utf-8", "vcf"),
        "csv" => (Format::Csv, "text/csv; charset=utf-8", "csv"),
        _ => return Err(bad_request("format is vcard or csv")),
    };
    let text = service::export(&state, auth.user.id, format, query.kind, query.reveal).await?;
    let disposition = format!("attachment; filename=\"readur-contacts.{extension}\"");
    let headers = [
        (header::CONTENT_TYPE, content_type.to_string()),
        (header::CONTENT_DISPOSITION, disposition),
    ];
    Ok((headers, text).into_response())
}

#[utoipa::path(post, path = "/api/parties/import", tag = "parties", security(("bearer_auth" = [])),
    request_body(content = String, content_type = "text/plain", description = "A vCard or CSV file, or the contacts of a Telegram export, in UTF-8, at most 32 MiB"),
    responses((status = 200, description = "What was added; nothing already recorded is changed", body = ImportOutcome),
              (status = 400, description = "Not an address book with names, or the export of a password manager (PASSWORD_FILE_REFUSED)")))]
pub async fn import_parties(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    body: String,
) -> Result<Json<ImportOutcome>, ApiError> {
    let outcome = service::import(&state, auth.user.id, &body).await;
    outcome.map(Json)
}

#[utoipa::path(post, path = "/api/parties/facts/decide", tag = "parties", security(("bearer_auth" = [])),
    request_body = DecideFacts,
    responses((status = 200, description = "How many proposals were decided. An accepted one replaces the current value of a field that holds one", body = u64)))]
pub async fn decide_party_facts(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(body): Json<DecideFacts>,
) -> Result<Json<u64>, ApiError> {
    let decided = service::decide(&state, auth.user.id, &body.fact_ids, body.accept).await;
    decided.map(Json)
}

#[utoipa::path(patch, path = "/api/parties/facts/{fact_id}", tag = "parties", security(("bearer_auth" = [])),
    params(("fact_id" = Uuid, Path, description = "Fact ID")),
    request_body(content = FactInput, description = "The members to change; null clears one"),
    responses((status = 200, description = "Fact changed, and accepted if it was a proposal", body = PartyRecord),
              (status = 400, description = "Invalid fact, or one that holds a password or other secret (SECRET_REFUSED)"),
              (status = 404, description = "Fact not found")))]
pub async fn update_party_fact(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(fact_id): Path<Uuid>,
    Json(patch): Json<serde_json::Map<String, serde_json::Value>>,
) -> Result<Json<PartyRecord>, ApiError> {
    let record = service::update_fact(&state, auth.user.id, fact_id, patch).await;
    record.map(Json)
}

#[utoipa::path(delete, path = "/api/parties/facts/{fact_id}", tag = "parties", security(("bearer_auth" = [])),
    params(("fact_id" = Uuid, Path, description = "Fact ID")),
    responses((status = 204, description = "Fact deleted"),
              (status = 404, description = "Fact not found")))]
pub async fn delete_party_fact(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(fact_id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    service::delete_fact(&state, auth.user.id, fact_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/api/parties/documents/{document_id}", tag = "parties", security(("bearer_auth" = [])),
    params(("document_id" = Uuid, Path, description = "Document ID")),
    responses((status = 200, description = "Who the document concerns, and the names in it without a record", body = DocumentParties),
              (status = 404, description = "Document not found")))]
pub async fn get_document_parties(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(document_id): Path<Uuid>,
) -> Result<Json<DocumentParties>, ApiError> {
    let parties = service::of_document(&state, auth.user.id, document_id).await;
    parties.map(Json)
}

#[utoipa::path(put, path = "/api/parties/documents/{document_id}/{id}", tag = "parties", security(("bearer_auth" = [])),
    params(("document_id" = Uuid, Path, description = "Document ID"), ("id" = Uuid, Path, description = "Record ID")),
    request_body = LinkParty,
    responses((status = 200, description = "Linked, or the roles of the link changed", body = DocumentParties),
              (status = 400, description = "Unknown role"),
              (status = 404, description = "Document or record not found")))]
pub async fn link_document_party(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path((document_id, id)): Path<(Uuid, Uuid)>,
    Json(body): Json<LinkParty>,
) -> Result<Json<DocumentParties>, ApiError> {
    let parties = service::link(&state, auth.user.id, document_id, id, body.roles).await;
    parties.map(Json)
}

#[utoipa::path(delete, path = "/api/parties/documents/{document_id}/{id}", tag = "parties", security(("bearer_auth" = [])),
    params(("document_id" = Uuid, Path, description = "Document ID"), ("id" = Uuid, Path, description = "Record ID")),
    responses((status = 204, description = "Unlinked; analysis will not link them again"),
              (status = 404, description = "They are not linked")))]
pub async fn unlink_document_party(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path((document_id, id)): Path<(Uuid, Uuid)>,
) -> Result<StatusCode, ApiError> {
    service::unlink(&state, auth.user.id, document_id, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/api/parties/{id}", tag = "parties", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Record ID"), RevealQuery),
    responses((status = 200, description = "Everything known about the party; secret values are masked unless reveal is true", body = PartyRecord),
              (status = 404, description = "Record not found")))]
pub async fn get_party(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Query(query): Query<RevealQuery>,
) -> Result<Json<PartyRecord>, ApiError> {
    let record = service::load(&state, auth.user.id, id, query.reveal).await;
    record.map(Json)
}

#[utoipa::path(patch, path = "/api/parties/{id}", tag = "parties", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Record ID")), request_body = RenameParty,
    responses((status = 200, description = "Renamed; the old name is kept as another name", body = PartyRecord),
              (status = 400, description = "Invalid name"),
              (status = 404, description = "Record not found")))]
pub async fn rename_party(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(body): Json<RenameParty>,
) -> Result<Json<PartyRecord>, ApiError> {
    let record = service::rename(&state, auth.user.id, id, &body.name).await;
    record.map(Json)
}

#[utoipa::path(delete, path = "/api/parties/{id}", tag = "parties", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Record ID")),
    responses((status = 204, description = "Record and its facts deleted; documents are kept"),
              (status = 404, description = "Record not found")))]
pub async fn delete_party(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    service::delete(&state, auth.user.id, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/api/parties/{id}/documents", tag = "parties", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Record ID"), PartyPageQuery),
    responses((status = 200, description = "Documents that concern the party, newest first by the date they carry", body = PartyDocumentPage),
              (status = 404, description = "Record not found")))]
pub async fn list_party_documents(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Query(query): Query<PartyPageQuery>,
) -> Result<Json<PartyDocumentPage>, ApiError> {
    let page = service::documents(&state, auth.user.id, id, query.limit, query.offset).await;
    page.map(Json)
}

#[utoipa::path(post, path = "/api/parties/{id}/facts", tag = "parties", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Record ID")), request_body = FactInput,
    responses((status = 201, description = "Fact added", body = PartyRecord),
              (status = 400, description = "Invalid fact, or one that holds a password or other secret (SECRET_REFUSED)"),
              (status = 404, description = "Record not found"),
              (status = 409, description = "The record already says this, or the field holds one value and has it")))]
pub async fn add_party_fact(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(body): Json<FactInput>,
) -> Result<(StatusCode, Json<PartyRecord>), ApiError> {
    let record = service::add_fact(&state, auth.user.id, id, body).await?;
    Ok((StatusCode::CREATED, Json(record)))
}

#[utoipa::path(post, path = "/api/parties/{id}/merge", tag = "parties", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "The record that stays")), request_body = OtherParty,
    responses((status = 200, description = "The other record is now part of this one", body = PartyRecord),
              (status = 400, description = "The records are of different kinds, or already one"),
              (status = 404, description = "Record not found")))]
pub async fn merge_party(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(body): Json<OtherParty>,
) -> Result<Json<PartyRecord>, ApiError> {
    let record = service::merge(&state, auth.user.id, id, body.party_id).await;
    record.map(Json)
}

#[utoipa::path(post, path = "/api/parties/{id}/separate", tag = "parties", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "The record that was merged into another")),
    responses((status = 200, description = "The record stands on its own again, with everything it had", body = PartyRecord),
              (status = 400, description = "The record is not merged into another"),
              (status = 404, description = "Record not found")))]
pub async fn separate_party(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Json<PartyRecord>, ApiError> {
    let record = service::separate(&state, auth.user.id, id).await;
    record.map(Json)
}

#[utoipa::path(post, path = "/api/parties/{id}/distinct", tag = "parties", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Record ID")), request_body = OtherParty,
    responses((status = 204, description = "The two are remembered as different and no longer offered for merging"),
              (status = 404, description = "Record not found")))]
pub async fn mark_party_distinct(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(body): Json<OtherParty>,
) -> Result<StatusCode, ApiError> {
    service::mark_distinct(&state, auth.user.id, id, body.party_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
