//! What is on the map, shared by the REST routes and the MCP tools.

use uuid::Uuid;

use super::knowledge::{bad_request, internal};
use crate::{
    db::places::RecordedAddress,
    errors::ApiError,
    models::photos::{
        FoundPlace, MapConfig, MapPlace, MapPlaces, MapPlacesQuery, PhotoCluster, PhotoFilter,
        PinAddress, PlaceSearch, UnplacedAddress,
    },
    places::{
        self, geocoder,
        tiles::{self, Tile},
        Place, Precision,
    },
    utils::bounds::check_text,
    AppState,
};

const MAX_ADDRESS_CHARS: usize = 1000;
const MAX_FOUND: usize = 8;

pub fn config(state: &AppState) -> MapConfig {
    let media = &state.config.media;
    MapConfig {
        background: media.tile_url.is_some(),
        attribution: media.tile_attribution.clone(),
        max_zoom: tiles::MAX_ZOOM,
        geocoder: media.geocoder_url.is_some(),
    }
}

pub async fn photos(
    state: &AppState,
    user_id: Uuid,
    filter: &PhotoFilter,
    zoom: u8,
) -> Result<Vec<PhotoCluster>, ApiError> {
    let bounds = super::photos::bounds(filter)?;
    let clusters = state.db.photo_clusters(user_id, filter, bounds, zoom).await;
    clusters.map_err(|e| internal("place the photos", e))
}

/// Every address in the user's records, where it is known to be, else where its commune or
/// province is. With a geocoder, exact positions of the others are asked for in the background.
pub async fn places(
    state: &AppState,
    user_id: Uuid,
    query: &MapPlacesQuery,
) -> Result<MapPlaces, ApiError> {
    let failed = |e| internal("place the addresses", e);
    let (addresses, known) = tokio::try_join!(
        state
            .db
            .recorded_addresses(user_id, query.kind, query.party_id),
        state.db.known_positions(user_id),
    )
    .map_err(failed)?;

    let mut placed = MapPlaces {
        places: Vec::new(),
        unplaced: Vec::new(),
    };
    let mut to_ask: Vec<String> = Vec::new();
    for recorded in addresses {
        let known = known.get(&places::plain(&recorded.address));
        if known.is_none() && geocoder::is_worth_asking(&recorded.address) {
            to_ask.push(recorded.address.clone());
        }
        match known.and_then(|k| Some((k.lat?, k.lon?, k))) {
            Some((lat, lon, known)) => {
                let precision = if known.on_street {
                    Precision::Street
                } else {
                    Precision::Exact
                };
                let at = (lat, lon, precision, known.by_user);
                placed.places.push(on_map(recorded, at));
            }
            None => match places::locate(&recorded.address) {
                Some((place, precision)) => {
                    let at = (place.lat, place.lon, precision, false);
                    placed.places.push(on_map(recorded, at));
                }
                None => placed.unplaced.push(UnplacedAddress {
                    fact_id: recorded.fact_id,
                    party: recorded.party,
                    field: recorded.field,
                    address: recorded.address,
                }),
            },
        }
    }
    if let Some(server) = state.config.media.geocoder_url.clone() {
        to_ask.sort();
        to_ask.dedup();
        if !to_ask.is_empty() {
            tokio::spawn(geocoder::fill(state.db.clone(), server, user_id, to_ask));
        }
    }
    Ok(placed)
}

fn on_map(
    recorded: RecordedAddress,
    (lat, lon, precision, pinned): (f64, f64, Precision, bool),
) -> MapPlace {
    MapPlace {
        fact_id: recorded.fact_id,
        party: recorded.party,
        field: recorded.field,
        address: recorded.address,
        start: recorded.start,
        end: recorded.end,
        lat,
        lon,
        precision,
        pinned,
    }
}

pub async fn pin(state: &AppState, user_id: Uuid, pin: &PinAddress) -> Result<(), ApiError> {
    if places::plain(&pin.address).is_empty() || !check_text(&pin.address, MAX_ADDRESS_CHARS) {
        return Err(bad_request("The address is empty or too long"));
    }
    let position = pin.position.map(|p| (p.lat, p.lon));
    if position.is_some_and(|(lat, lon)| !places::is_position(lat, lon)) {
        return Err(bad_request("position is not on the earth"));
    }
    let pinned = state.db.pin_address(user_id, &pin.address, position).await;
    pinned.map_err(|e| internal("remember the position", e))
}

/// Places by name, address or coordinates. The geocoder, when one is set up, is asked only when
/// told to: it is somebody else's server, and not made for suggestions while typing.
pub async fn search(
    state: &AppState,
    PlaceSearch { query, online }: &PlaceSearch,
) -> Result<Vec<FoundPlace>, ApiError> {
    if !check_text(query, MAX_ADDRESS_CHARS) {
        return Err(bad_request("The query is too long"));
    }
    let mut found: Vec<Place> = Vec::new();
    if let Some(server) = &state.config.media.geocoder_url {
        if *online && !query.trim().is_empty() && places::coordinates(query).is_none() {
            let answer = geocoder::find(server, query).await;
            let answer = answer.inspect_err(|e| tracing::warn!("Geocoder: {e:#}"));
            // The whole address it found: the way to see that it is the right one.
            found.extend(answer.unwrap_or_default().into_iter().map(|f| Place {
                name: f.name,
                region: None,
                country: String::new(),
                lat: f.lat,
                lon: f.lon,
            }));
        }
    }
    found.extend(places::locate(query).map(|(place, _)| place));
    found.extend(places::suggest(query, MAX_FOUND));
    let mut shown: Vec<FoundPlace> = Vec::new();
    for place in found {
        let label = place.label();
        if !shown.iter().any(|s| s.label == label) {
            shown.push(FoundPlace { place, label });
        }
    }
    shown.truncate(MAX_FOUND);
    Ok(shown)
}

/// A square of the background, with its type.
pub async fn tile(
    state: &AppState,
    z: u8,
    x: u32,
    y: u32,
) -> Result<(Vec<u8>, &'static str), ApiError> {
    let pattern = state.config.media.tile_url.as_deref();
    let (Some(pattern), Some(tile)) = (pattern, Tile::new(z, x, y)) else {
        return Err(ApiError::NotFound);
    };
    let cache = state.file_service.get_subdirectory_path("map_tiles");
    let picture = tiles::tile(&cache, pattern, tile).await.map_err(|e| {
        tracing::warn!("Map tile {z}/{x}/{y}: {e:#}");
        ApiError::NotFound
    })?;
    let kind = tiles::content_type(&picture).unwrap_or("image/png");
    Ok((picture, kind))
}
