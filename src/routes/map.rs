//! `/api/map`: photos and addresses on the map.

use std::sync::Arc;

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{Json, Response},
    routing::{get, put},
    Router,
};
use serde::Deserialize;
use utoipa::IntoParams;

use super::photos::picture;
use crate::{
    auth::AuthUser,
    errors::ApiError,
    models::photos::{
        FoundPlace, MapConfig, MapPlaces, MapPlacesQuery, PhotoCluster, PhotoFilter, PinAddress,
        PlaceSearch,
    },
    services::map as service,
    AppState,
};

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/config", get(get_map_config))
        .route("/photos", get(list_map_photos))
        .route("/places", get(list_map_places))
        .route("/search", get(search_places))
        .route("/pins", put(pin_address))
        .route("/tiles/{z}/{x}/{y}", get(get_map_tile))
}

#[utoipa::path(get, path = "/api/map/config", tag = "map", security(("bearer_auth" = [])),
    responses((status = 200, description = "What the map can do on this server", body = MapConfig)))]
pub async fn get_map_config(
    State(state): State<Arc<AppState>>,
    _auth: AuthUser,
) -> Json<MapConfig> {
    Json(service::config(&state))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ZoomQuery {
    /// 0 (the world) to 19 (a street)
    pub zoom: u8,
}

#[utoipa::path(get, path = "/api/map/photos", tag = "map", security(("bearer_auth" = [])),
    params(PhotoFilter, ZoomQuery),
    responses((status = 200, description = "Photos with a position, those close together at this zoom as one", body = Vec<PhotoCluster>),
              (status = 400, description = "Invalid bounds")))]
pub async fn list_map_photos(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Query(filter): Query<PhotoFilter>,
    Query(query): Query<ZoomQuery>,
) -> Result<Json<Vec<PhotoCluster>>, ApiError> {
    let clusters = service::photos(&state, auth.user.id, &filter, query.zoom).await;
    clusters.map(Json)
}

#[utoipa::path(get, path = "/api/map/places", tag = "map", security(("bearer_auth" = [])),
    params(MapPlacesQuery),
    responses((status = 200, description = "Every address and place in the records of people and organisations", body = MapPlaces)))]
pub async fn list_map_places(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Query(query): Query<MapPlacesQuery>,
) -> Result<Json<MapPlaces>, ApiError> {
    service::places(&state, auth.user.id, &query)
        .await
        .map(Json)
}

#[utoipa::path(get, path = "/api/map/search", tag = "map", security(("bearer_auth" = [])),
    params(PlaceSearch),
    responses((status = 200, description = "Places by name, address or coordinates", body = Vec<FoundPlace>)))]
pub async fn search_places(
    State(state): State<Arc<AppState>>,
    _auth: AuthUser,
    Query(query): Query<PlaceSearch>,
) -> Result<Json<Vec<FoundPlace>>, ApiError> {
    service::search(&state, &query).await.map(Json)
}

#[utoipa::path(put, path = "/api/map/pins", tag = "map", security(("bearer_auth" = [])),
    request_body = PinAddress,
    responses((status = 204, description = "The address is shown there, in every record that has it"),
              (status = 400, description = "No address, or a position that is not on the earth")))]
pub async fn pin_address(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(body): Json<PinAddress>,
) -> Result<StatusCode, ApiError> {
    service::pin(&state, auth.user.id, &body).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/api/map/tiles/{z}/{x}/{y}", tag = "map", security(("bearer_auth" = [])),
    params(("z" = u8, Path, description = "Zoom, 0 to 19"), ("x" = u32, Path, description = "Column"), ("y" = u32, Path, description = "Row")),
    responses((status = 200, description = "A square of the map's background, fetched and kept by the server", content_type = "image/png"),
              (status = 404, description = "No such square, the background is turned off, or the map server cannot be reached")))]
pub async fn get_map_tile(
    State(state): State<Arc<AppState>>,
    _auth: AuthUser,
    Path((z, x, y)): Path<(u8, u32, u32)>,
) -> Result<Response, ApiError> {
    let (data, content_type) = service::tile(&state, z, x, y).await?;
    Ok(picture(data, content_type))
}
