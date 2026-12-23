//! `/api/photos`: the photo library.

use std::sync::Arc;

use axum::{
    extract::{Path, Query, State},
    http::header,
    response::{IntoResponse, Json, Response},
    routing::get,
    Router,
};
use serde::Deserialize;
use utoipa::IntoParams;
use uuid::Uuid;

use crate::{
    auth::AuthUser,
    errors::ApiError,
    models::photos::{
        ChangePhotos, PhotoAlbum, PhotoDetail, PhotoFilter, PhotoMonth, PhotoPage, PhotoPageQuery,
        PhotoStatus,
    },
    photos::render::Size,
    services::photos as service,
    AppState,
};

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/", get(list_photos).patch(change_photos))
        .route("/months", get(list_photo_months))
        .route("/albums", get(list_photo_albums))
        .route("/status", get(get_photo_status))
        .route("/{id}", get(get_photo))
        .route("/{id}/image", get(get_photo_image))
}

/// A picture made from the user's own, kept by their browser only. It changes with nothing but
/// the program, so a week is safe.
pub(super) fn picture(data: Vec<u8>, content_type: &'static str) -> Response {
    let headers = [
        (header::CONTENT_TYPE, content_type),
        (header::CACHE_CONTROL, "private, max-age=604800"),
    ];
    (headers, data).into_response()
}

#[utoipa::path(get, path = "/api/photos", tag = "photos", security(("bearer_auth" = [])),
    params(PhotoFilter, PhotoPageQuery),
    responses((status = 200, description = "Photos, newest first by the time they were taken", body = PhotoPage),
              (status = 400, description = "Unknown cursor, or invalid bounds")))]
pub async fn list_photos(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Query(filter): Query<PhotoFilter>,
    Query(page): Query<PhotoPageQuery>,
) -> Result<Json<PhotoPage>, ApiError> {
    let photos = service::list(&state, auth.user.id, &filter, &page).await;
    photos.map(Json)
}

#[utoipa::path(patch, path = "/api/photos", tag = "photos", security(("bearer_auth" = [])),
    request_body = ChangePhotos,
    responses((status = 200, description = "How many of the photos were changed. The files are not", body = u64),
              (status = 400, description = "No photos, too many, or an impossible time or position"),
              (status = 404, description = "None of the photos exist")))]
pub async fn change_photos(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(body): Json<ChangePhotos>,
) -> Result<Json<u64>, ApiError> {
    service::change(&state, auth.user.id, &body).await.map(Json)
}

#[utoipa::path(get, path = "/api/photos/months", tag = "photos", security(("bearer_auth" = [])),
    params(PhotoFilter),
    responses((status = 200, description = "How many photos each month has, newest first", body = Vec<PhotoMonth>)))]
pub async fn list_photo_months(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Query(filter): Query<PhotoFilter>,
) -> Result<Json<Vec<PhotoMonth>>, ApiError> {
    let months = service::months(&state, auth.user.id, &filter).await;
    months.map(Json)
}

#[utoipa::path(get, path = "/api/photos/albums", tag = "photos", security(("bearer_auth" = [])),
    responses((status = 200, description = "Groups of documents with photos in them", body = Vec<PhotoAlbum>)))]
pub async fn list_photo_albums(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
) -> Result<Json<Vec<PhotoAlbum>>, ApiError> {
    service::albums(&state, auth.user.id).await.map(Json)
}

#[utoipa::path(get, path = "/api/photos/status", tag = "photos", security(("bearer_auth" = [])),
    responses((status = 200, description = "How many photos there are, and how far reading them has got", body = PhotoStatus)))]
pub async fn get_photo_status(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
) -> Result<Json<PhotoStatus>, ApiError> {
    service::status(&state, auth.user.id).await.map(Json)
}

#[utoipa::path(get, path = "/api/photos/{id}", tag = "photos", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Document ID of the photo")),
    responses((status = 200, description = "The photo, what the camera wrote, and the people in it", body = PhotoDetail),
              (status = 404, description = "Photo not found")))]
pub async fn get_photo(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Json<PhotoDetail>, ApiError> {
    service::load(&state, auth.user.id, id).await.map(Json)
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SizeQuery {
    /// thumb (512 pixels) or large (2048 pixels); thumb when left out
    #[serde(default)]
    pub size: Size,
}

#[utoipa::path(get, path = "/api/photos/{id}/image", tag = "photos", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Document ID of the photo"), SizeQuery),
    responses((status = 200, description = "The photo upright, as JPEG", content_type = "image/jpeg"),
              (status = 404, description = "Photo not found, or its file cannot be read")))]
pub async fn get_photo_image(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Query(query): Query<SizeQuery>,
) -> Result<Response, ApiError> {
    let data = service::image(&state, auth.user.id, id, query.size).await?;
    Ok(picture(data, "image/jpeg"))
}
