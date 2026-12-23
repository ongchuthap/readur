//! Photos, the faces in them, and the map, as the API shows them.

use chrono::NaiveDateTime;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use ts_rs::TS;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::parties::PartyRef;
use crate::parties::catalogue::PartyKind;
use crate::places::{Place, Precision};

/// Which photos. Everything given has to hold.
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PhotoFilter {
    /// Words of the name, place, album, label, summary, camera or people in it.
    pub query: Option<String>,
    /// Taken on this day or later.
    pub from: Option<chrono::NaiveDate>,
    /// Taken on this day or earlier.
    pub to: Option<chrono::NaiveDate>,
    /// Photos of this person, by record.
    pub party_id: Option<Uuid>,
    /// Photos with a face of this group.
    pub face_group_id: Option<Uuid>,
    /// Photos in this group of documents (album).
    pub album_id: Option<Uuid>,
    pub favorite: Option<bool>,
    /// With or without a position.
    pub located: Option<bool>,
    /// Within these degrees: west,south,east,north.
    pub bounds: Option<String>,
    /// Pictures of papers instead of photos.
    #[serde(default)]
    pub papers: bool,
}

#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PhotoPageQuery {
    /// Photos per page, 1 to 500; 100 when left out.
    pub limit: Option<i64>,
    /// `next` of the page before.
    pub cursor: Option<String>,
}

#[derive(Debug, Clone, Serialize, FromRow, ToSchema, TS)]
#[ts(export)]
pub struct Photo {
    /// Also the id of the document.
    pub id: Uuid,
    pub name: String,
    /// The clock on the wall where it was taken.
    pub taken_at: NaiveDateTime,
    /// As shown; null until the file has been read.
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    /// "Hoàn Kiếm, Hà Nội"
    pub place: Option<String>,
    pub favorite: bool,
    /// pending, processing, done or failed: whether the file has been read.
    pub status: String,
}

#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct PhotoPage {
    pub photos: Vec<Photo>,
    /// Pass as `cursor` for the next page; null on the last.
    pub next: Option<String>,
}

/// How many photos a month has.
#[derive(Debug, Clone, Serialize, FromRow, ToSchema, TS)]
#[ts(export)]
pub struct PhotoMonth {
    pub year: i32,
    pub month: i32,
    #[ts(type = "number")]
    pub count: i64,
    /// A photo to show it by: a favourite if there is one.
    pub cover_id: Uuid,
}

/// A group of documents with photos in it.
#[derive(Debug, Clone, Serialize, FromRow, ToSchema, TS)]
#[ts(export)]
pub struct PhotoAlbum {
    /// Also the id of the group.
    pub id: Uuid,
    pub name: String,
    /// Photos right in it, not in the groups inside it.
    #[ts(type = "number")]
    pub count: i64,
    pub cover_id: Uuid,
}

/// A face in a photo.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct PhotoFace {
    pub id: Uuid,
    pub group_id: Uuid,
    /// Left, top, width and height as shares of the photo's sides.
    pub area: [f32; 4],
    pub person: Option<PartyRef>,
}

#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct PhotoDetail {
    #[serde(flatten)]
    #[ts(flatten)]
    pub photo: Photo,
    /// False for a picture of a paper.
    pub is_photo: bool,
    /// exif, name, file or user: what says when it was taken.
    pub taken_from: String,
    /// exif or user
    pub location_from: Option<String>,
    /// ISO 3166 code
    pub country: Option<String>,
    pub camera: Option<String>,
    /// lens, exposure, aperture, iso, focal_length, altitude, software, artist, copyright,
    /// description; those the file gives.
    #[ts(type = "Record<string, string | number>")]
    pub details: serde_json::Value,
    #[ts(type = "number")]
    pub file_size: i64,
    pub mime_type: String,
    pub summary: Option<String>,
    /// Why the file could not be read.
    pub error: Option<String>,
    pub faces: Vec<PhotoFace>,
    /// Whether faces have been looked for.
    pub faces_read: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct Position {
    pub lat: f64,
    pub lon: f64,
}

/// What to change about photos; what is left out stays.
#[derive(Debug, Clone, Default, Deserialize, ToSchema, TS)]
#[ts(export, optional_fields)]
pub struct ChangePhotos {
    /// At most 1000.
    pub ids: Vec<Uuid>,
    pub favorite: Option<bool>,
    /// False moves a picture out of the photo library, true into it.
    pub is_photo: Option<bool>,
    pub taken_at: Option<NaiveDateTime>,
    /// Moves the time, for a camera whose clock was wrong.
    pub shift_minutes: Option<i32>,
    pub position: Option<Position>,
    /// Takes the position away.
    #[serde(default)]
    pub remove_position: Option<bool>,
    /// Goes back to the time and position the file gives, and reads it again.
    #[serde(default)]
    pub reset: Option<bool>,
}

/// How far reading the photos has got, and whether people are recognised.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct PhotoStatus {
    #[ts(type = "number")]
    pub photos: i64,
    #[ts(type = "number")]
    pub papers: i64,
    #[ts(type = "number")]
    pub located: i64,
    #[ts(type = "number")]
    pub favorites: i64,
    /// Files not read yet.
    #[ts(type = "number")]
    pub waiting: i64,
    #[ts(type = "number")]
    pub failed: i64,
    /// Photos faces have not been looked for in.
    #[ts(type = "number")]
    pub faces_waiting: i64,
    #[ts(type = "number")]
    pub faces: i64,
    /// The face models are on the server.
    pub faces_installed: bool,
    /// The user wants faces looked for.
    pub faces_enabled: bool,
}

/// Faces that are one person.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct FaceGroup {
    pub id: Uuid,
    /// Who it is, once someone said so.
    pub person: Option<PartyRef>,
    pub hidden: bool,
    #[ts(type = "number")]
    pub photo_count: i64,
    /// The face to show it by.
    pub cover_face_id: Uuid,
}

#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct FaceGroupQuery {
    /// The hidden ones instead of the others.
    #[serde(default)]
    pub hidden: bool,
    /// Only those with a name, or only those without.
    pub named: Option<bool>,
    /// At least this many photos; 1 when left out.
    pub min_photos: Option<i64>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct FaceGroupPage {
    pub groups: Vec<FaceGroup>,
    #[ts(type = "number")]
    pub total: i64,
}

/// A face and the photo it is in.
#[derive(Debug, Clone, Serialize, FromRow, ToSchema, TS)]
#[ts(export)]
pub struct GroupedFace {
    pub id: Uuid,
    pub photo_id: Uuid,
    pub taken_at: NaiveDateTime,
    /// Someone put it in this group.
    pub confirmed: bool,
}

/// Who a group of faces is.
#[derive(Debug, Clone, Default, Deserialize, ToSchema, TS)]
#[ts(export, optional_fields)]
pub struct ChangeFaceGroup {
    /// The person's record.
    pub party_id: Option<Uuid>,
    /// Or their name: the record of that name, or a new one.
    pub name: Option<String>,
    /// Nobody in particular any more.
    pub remove_name: Option<bool>,
    /// Not shown and not asked about.
    pub hidden: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct OtherFaceGroup {
    pub other_id: Uuid,
}

/// Where faces go: one of the four, or nowhere (somebody else, unknown).
#[derive(Debug, Clone, Default, Deserialize, ToSchema, TS)]
#[ts(export, optional_fields)]
pub struct MoveFaces {
    pub face_ids: Vec<Uuid>,
    pub group_id: Option<Uuid>,
    pub party_id: Option<Uuid>,
    pub name: Option<String>,
}

/// Two groups that may be one person.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct FaceQuestion {
    pub first: FaceGroup,
    pub second: FaceGroup,
}

#[derive(Debug, Clone, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct FaceSettings {
    pub enabled: bool,
}

/// What the map can do on this server.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct MapConfig {
    /// Whether there is a background to draw.
    pub background: bool,
    pub attribution: String,
    pub max_zoom: u8,
    /// Whether exact addresses are looked up online.
    pub geocoder: bool,
}

/// Photos close together at one size of the map.
#[derive(Debug, Clone, Serialize, FromRow, ToSchema, TS)]
#[ts(export)]
pub struct PhotoCluster {
    pub lat: f64,
    pub lon: f64,
    #[ts(type = "number")]
    pub count: i64,
    pub cover_id: Uuid,
    /// The corners of what is in it.
    pub west: f64,
    pub south: f64,
    pub east: f64,
    pub north: f64,
}

#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct MapPlacesQuery {
    pub kind: Option<PartyKind>,
    pub party_id: Option<Uuid>,
}

/// An address or place in a record, and where it is.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct MapPlace {
    pub fact_id: Uuid,
    pub party: PartyRef,
    /// The field of the record: address.current, birth.place, ...
    pub field: String,
    pub address: String,
    pub start: Option<String>,
    pub end: Option<String>,
    pub lat: f64,
    pub lon: f64,
    pub precision: Precision,
    /// Set by hand, so it can be put back.
    pub pinned: bool,
}

#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct MapPlaces {
    pub places: Vec<MapPlace>,
    /// Addresses that could not be placed.
    pub unplaced: Vec<UnplacedAddress>,
}

#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct UnplacedAddress {
    pub fact_id: Uuid,
    pub party: PartyRef,
    pub field: String,
    pub address: String,
}

/// An address put on the map by hand.
#[derive(Debug, Clone, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct PinAddress {
    pub address: String,
    /// Null goes back to where the server places it.
    pub position: Option<Position>,
}

#[derive(Debug, Clone, Deserialize, IntoParams, JsonSchema)]
#[into_params(parameter_in = Query)]
pub struct PlaceSearch {
    /// A name, an address, or latitude, longitude.
    pub query: String,
    /// Also asks the online geocoder for the exact address, when the server has one.
    #[serde(default)]
    pub online: bool,
}

/// A place found by name or address.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct FoundPlace {
    #[serde(flatten)]
    #[ts(flatten)]
    pub place: Place,
    pub label: String,
}
