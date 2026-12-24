//! `/api/parties`: who has to do with whom, and names where they are written.

use std::sync::Arc;

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::Json,
    routing::{get, post, put},
    Router,
};
use uuid::Uuid;

use crate::{
    auth::AuthUser,
    errors::ApiError,
    models::{
        linking::{
            Around, AroundQuery, Clusters, ClustersQuery, Connection, ConnectionQuery,
            DocumentAround, Evidence, EvidenceQuery, FamilyQuery, FamilyTree, LinkingState,
            Mentions, NamesInText, ResolveNames, ResolvedName, SelfParty, SetLinking,
            SetOffDiagram, SetSelfParty,
        },
        parties::PartyPageQuery,
    },
    services::linking as service,
    AppState,
};

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/{id}/around", get(get_party_around))
        .route("/{id}/family", get(get_party_family))
        .route("/{id}/mentions", get(get_party_mentions))
        .route("/connection", get(get_party_connection))
        .route("/evidence", get(get_link_evidence))
        .route("/clusters", get(get_party_clusters))
        .route("/documents/{document_id}/around", get(get_document_around))
        .route("/documents/{document_id}/names", get(get_document_names))
        .route("/resolve", post(resolve_names))
        .route("/self", get(get_self_party).put(set_self_party))
        .route("/linking", get(get_linking).put(set_linking))
        .route("/{id}/diagram", put(set_party_diagram))
}

#[utoipa::path(get, path = "/api/parties/{id}/around", tag = "parties", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Record ID"), AroundQuery),
    responses((status = 200, description = "Who has to do with the record, those worth showing first, and how they are linked among themselves", body = Around),
              (status = 404, description = "Record or document not found, or not yours"),
              (status = 400, description = "Invalid query")))]
pub async fn get_party_around(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Query(query): Query<AroundQuery>,
) -> Result<Json<Around>, ApiError> {
    service::around(&state, auth.user.id, id, query)
        .await
        .map(Json)
}

#[utoipa::path(get, path = "/api/parties/{id}/family", tag = "parties", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Record ID of a person"), FamilyQuery),
    responses((status = 200, description = "The person's family in generations", body = FamilyTree),
              (status = 404, description = "Record or document not found, or not yours"),
              (status = 400, description = "Invalid query")))]
pub async fn get_party_family(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Query(query): Query<FamilyQuery>,
) -> Result<Json<FamilyTree>, ApiError> {
    service::family(&state, auth.user.id, id, query)
        .await
        .map(Json)
}

#[utoipa::path(get, path = "/api/parties/{id}/mentions", tag = "parties", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Record ID"), PartyPageQuery),
    responses((status = 200, description = "Comments, notes and documents that name the record", body = Mentions),
              (status = 404, description = "Record or document not found, or not yours")))]
pub async fn get_party_mentions(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Query(page): Query<PartyPageQuery>,
) -> Result<Json<Mentions>, ApiError> {
    service::mentions(&state, auth.user.id, id, page.limit, page.offset)
        .await
        .map(Json)
}

#[utoipa::path(get, path = "/api/parties/connection", tag = "parties", security(("bearer_auth" = [])),
    params(ConnectionQuery),
    responses((status = 200, description = "How two records are linked through others: at most three ways of at most four steps", body = Connection),
              (status = 404, description = "Record or document not found, or not yours"),
              (status = 400, description = "Invalid query")))]
pub async fn get_party_connection(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Query(query): Query<ConnectionQuery>,
) -> Result<Json<Connection>, ApiError> {
    service::connection(&state, auth.user.id, query)
        .await
        .map(Json)
}

#[utoipa::path(get, path = "/api/parties/evidence", tag = "parties", security(("bearer_auth" = [])),
    params(EvidenceQuery),
    responses((status = 200, description = "What stands behind the link of two records: statements with their quotes, and the documents both are in", body = Evidence),
              (status = 404, description = "Record or document not found, or not yours")))]
pub async fn get_link_evidence(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Query(query): Query<EvidenceQuery>,
) -> Result<Json<Evidence>, ApiError> {
    service::evidence(&state, auth.user.id, query)
        .await
        .map(Json)
}

#[utoipa::path(get, path = "/api/parties/clusters", tag = "parties", security(("bearer_auth" = [])),
    params(ClustersQuery),
    responses((status = 200, description = "The archive in groups of records that have to do with each other, or the records of one group", body = Clusters),
              (status = 404, description = "Record or document not found, or not yours"),
              (status = 400, description = "Invalid query")))]
pub async fn get_party_clusters(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Query(query): Query<ClustersQuery>,
) -> Result<Json<Clusters>, ApiError> {
    service::clusters(&state, auth.user.id, query)
        .await
        .map(Json)
}

#[utoipa::path(get, path = "/api/parties/documents/{document_id}/around", tag = "parties", security(("bearer_auth" = [])),
    params(("document_id" = Uuid, Path, description = "Document ID")),
    responses((status = 200, description = "Who the document names, the documents linked with it, and how those named are linked", body = DocumentAround),
              (status = 404, description = "Record or document not found, or not yours")))]
pub async fn get_document_around(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(document_id): Path<Uuid>,
) -> Result<Json<DocumentAround>, ApiError> {
    service::around_document(&state, auth.user.id, document_id)
        .await
        .map(Json)
}

#[utoipa::path(get, path = "/api/parties/documents/{document_id}/names", tag = "parties", security(("bearer_auth" = [])),
    params(("document_id" = Uuid, Path, description = "Document ID")),
    responses((status = 200, description = "The names in the document's text, where they stand in UTF-16 units, and the record each means", body = NamesInText),
              (status = 404, description = "Record or document not found, or not yours")))]
pub async fn get_document_names(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(document_id): Path<Uuid>,
) -> Result<Json<NamesInText>, ApiError> {
    service::names_in_text(&state, auth.user.id, document_id)
        .await
        .map(Json)
}

#[utoipa::path(post, path = "/api/parties/resolve", tag = "parties", security(("bearer_auth" = [])),
    request_body = ResolveNames,
    responses((status = 200, description = "The record or document each name written as [[Name]] stands for", body = Vec<ResolvedName>),
              (status = 400, description = "Invalid query")))]
pub async fn resolve_names(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(body): Json<ResolveNames>,
) -> Result<Json<Vec<ResolvedName>>, ApiError> {
    service::resolve(&state, auth.user.id, body.names)
        .await
        .map(Json)
}

#[utoipa::path(get, path = "/api/parties/self", tag = "parties", security(("bearer_auth" = [])),
    responses((status = 200, description = "The user's own record", body = SelfParty)))]
pub async fn get_self_party(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
) -> Result<Json<SelfParty>, ApiError> {
    service::myself(&state, auth.user.id).await.map(Json)
}

#[utoipa::path(put, path = "/api/parties/self", tag = "parties", security(("bearer_auth" = [])),
    request_body = SetSelfParty,
    responses((status = 200, description = "The user's own record; it is left out of groups and connections", body = SelfParty),
              (status = 404, description = "Record or document not found, or not yours"),
              (status = 400, description = "Invalid query")))]
pub async fn set_self_party(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(body): Json<SetSelfParty>,
) -> Result<Json<SelfParty>, ApiError> {
    service::set_myself(&state, auth.user.id, body.party_id)
        .await
        .map(Json)
}

#[utoipa::path(get, path = "/api/parties/linking", tag = "parties", security(("bearer_auth" = [])),
    responses((status = 200, description = "Whether names in documents are read and linked, and how many documents are still to be read", body = LinkingState)))]
pub async fn get_linking(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
) -> Result<Json<LinkingState>, ApiError> {
    service::state_of(&state, auth.user.id).await.map(Json)
}

#[utoipa::path(put, path = "/api/parties/linking", tag = "parties", security(("bearer_auth" = [])),
    request_body = SetLinking,
    responses((status = 200, description = "Switched. Off takes away what was found and nobody confirmed; on reads every document again", body = LinkingState)))]
pub async fn set_linking(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(body): Json<SetLinking>,
) -> Result<Json<LinkingState>, ApiError> {
    service::set_enabled(&state, auth.user.id, body.enabled)
        .await
        .map(Json)
}

#[utoipa::path(put, path = "/api/parties/{id}/diagram", tag = "parties", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Record ID")),
    request_body = SetOffDiagram,
    responses((status = 204, description = "The record is left out of every diagram, or back on them"),
              (status = 404, description = "Record not found, or not yours")))]
pub async fn set_party_diagram(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(body): Json<SetOffDiagram>,
) -> Result<StatusCode, ApiError> {
    service::set_off_diagram(&state, auth.user.id, id, body.off_diagram).await?;
    Ok(StatusCode::NO_CONTENT)
}
