//! `/api/faces`: the people in photos.

use std::sync::Arc;

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{Json, Response},
    routing::{delete, get, patch, post, put},
    Router,
};
use uuid::Uuid;

use super::photos::picture;
use crate::{
    auth::AuthUser,
    errors::ApiError,
    models::{
        parties::PartyPageQuery,
        photos::{
            ChangeFaceGroup, FaceGroup, FaceGroupPage, FaceGroupQuery, FaceQuestion, FaceSettings,
            GroupedFace, MoveFaces, OtherFaceGroup, PhotoStatus,
        },
    },
    services::photos as service,
    AppState,
};

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/", delete(delete_faces))
        .route("/groups", get(list_face_groups))
        .route("/groups/{id}", patch(change_face_group))
        .route("/groups/{id}/faces", get(list_group_faces))
        .route("/groups/{id}/merge", post(merge_face_groups))
        .route("/groups/{id}/distinct", post(mark_face_groups_distinct))
        .route("/questions", get(list_face_questions))
        .route("/move", post(move_faces))
        .route("/settings", put(change_face_settings))
        .route("/{id}/image", get(get_face_image))
}

#[utoipa::path(delete, path = "/api/faces", tag = "faces", security(("bearer_auth" = [])),
    responses((status = 200, description = "How many faces were deleted. Faces are not looked for again until that is turned on", body = u64)))]
pub async fn delete_faces(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
) -> Result<Json<u64>, ApiError> {
    service::delete_faces(&state, auth.user.id).await.map(Json)
}

#[utoipa::path(get, path = "/api/faces/groups", tag = "faces", security(("bearer_auth" = [])),
    params(FaceGroupQuery),
    responses((status = 200, description = "The people in the photos: named ones by name, then the others by how often they appear", body = FaceGroupPage)))]
pub async fn list_face_groups(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Query(query): Query<FaceGroupQuery>,
) -> Result<Json<FaceGroupPage>, ApiError> {
    let groups = service::face_groups(&state, auth.user.id, &query).await;
    groups.map(Json)
}

#[utoipa::path(patch, path = "/api/faces/groups/{id}", tag = "faces", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Face group ID")), request_body = ChangeFaceGroup,
    responses((status = 200, description = "Who it is was changed; their photos are linked to the person's record", body = FaceGroup),
              (status = 400, description = "The record is an organisation"),
              (status = 404, description = "Group or record not found"),
              (status = 409, description = "Several people have this name")))]
pub async fn change_face_group(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(body): Json<ChangeFaceGroup>,
) -> Result<Json<FaceGroup>, ApiError> {
    let group = service::change_face_group(&state, auth.user.id, id, &body).await;
    group.map(Json)
}

#[utoipa::path(get, path = "/api/faces/groups/{id}/faces", tag = "faces", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Face group ID"), PartyPageQuery),
    responses((status = 200, description = "Every face of the person, newest photo first", body = Vec<GroupedFace>),
              (status = 404, description = "Group not found")))]
pub async fn list_group_faces(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Query(page): Query<PartyPageQuery>,
) -> Result<Json<Vec<GroupedFace>>, ApiError> {
    let faces = service::faces_of_group(&state, auth.user.id, id, page.limit, page.offset).await;
    faces.map(Json)
}

#[utoipa::path(post, path = "/api/faces/groups/{id}/merge", tag = "faces", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Group to keep")), request_body = OtherFaceGroup,
    responses((status = 200, description = "Both are the same person now", body = FaceGroup),
              (status = 404, description = "Group not found")))]
pub async fn merge_face_groups(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(body): Json<OtherFaceGroup>,
) -> Result<Json<FaceGroup>, ApiError> {
    let group = service::merge_face_groups(&state, auth.user.id, id, body.other_id).await;
    group.map(Json)
}

#[utoipa::path(post, path = "/api/faces/groups/{id}/distinct", tag = "faces", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Face group ID")), request_body = OtherFaceGroup,
    responses((status = 204, description = "Remembered; it is not asked again"),
              (status = 404, description = "Group not found")))]
pub async fn mark_face_groups_distinct(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(body): Json<OtherFaceGroup>,
) -> Result<StatusCode, ApiError> {
    service::set_face_groups_apart(&state, auth.user.id, id, body.other_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/api/faces/questions", tag = "faces", security(("bearer_auth" = [])),
    responses((status = 200, description = "Groups that may be the same person, likeliest first", body = Vec<FaceQuestion>)))]
pub async fn list_face_questions(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
) -> Result<Json<Vec<FaceQuestion>>, ApiError> {
    service::questions(&state, auth.user.id).await.map(Json)
}

#[utoipa::path(post, path = "/api/faces/move", tag = "faces", security(("bearer_auth" = [])),
    request_body = MoveFaces,
    responses((status = 200, description = "How many faces were moved: to a group, a record, a name, or, with none of these, to a group of their own", body = u64),
              (status = 404, description = "Faces, group or record not found"),
              (status = 409, description = "Several people have this name")))]
pub async fn move_faces(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(body): Json<MoveFaces>,
) -> Result<Json<u64>, ApiError> {
    let moved = service::move_faces(&state, auth.user.id, &body).await;
    moved.map(Json)
}

#[utoipa::path(put, path = "/api/faces/settings", tag = "faces", security(("bearer_auth" = [])),
    request_body = FaceSettings,
    responses((status = 200, description = "Whether faces are looked for was changed", body = PhotoStatus)))]
pub async fn change_face_settings(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(body): Json<FaceSettings>,
) -> Result<Json<PhotoStatus>, ApiError> {
    let status = service::set_face_recognition(&state, auth.user.id, body.enabled).await;
    status.map(Json)
}

#[utoipa::path(get, path = "/api/faces/{id}/image", tag = "faces", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Face ID")),
    responses((status = 200, description = "The face, cut out of its photo, as JPEG", content_type = "image/jpeg"),
              (status = 404, description = "Face not found")))]
pub async fn get_face_image(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Response, ApiError> {
    let data = service::face_image(&state, auth.user.id, id).await?;
    Ok(picture(data, "image/jpeg"))
}
