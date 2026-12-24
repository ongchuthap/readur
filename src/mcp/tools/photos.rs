//! Tools for photos, the people in them and the map. They run the checks of `services/photos.rs`
//! and `services/map.rs`, as the REST routes do.

use base64ct::{Base64, Encoding};
use http::request::Parts;
use rmcp::{
    handler::server::{tool::Extension, wrapper::Parameters},
    model::{CallToolResult, ContentBlock},
    tool, tool_router, ErrorData as McpError,
};
use serde::Deserialize;
use uuid::Uuid;

use super::knowledge::failure;
use crate::{
    errors::ApiError,
    mcp::{format, when, ReadurMcp},
    models::photos::{
        ChangeFaceGroup, ChangePhotos, FaceGroup, FaceGroupQuery, MapPlacesQuery, MoveFaces, Photo,
        PhotoDetail, PhotoFilter, PhotoPageQuery, PinAddress, PlaceSearch, Position,
    },
    parties::catalogue::PartyKind,
    photos::render::Size,
    services::{map, photos as service},
};

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FindPhotosParams {
    /// Words of the name, place, album, label, summary, camera or people in it. Accents do not
    /// matter.
    pub query: Option<String>,
    /// Taken on this day or later, e.g. "2024-05-15".
    #[serde(default, deserialize_with = "when::day")]
    #[schemars(with = "Option<String>")]
    pub from: Option<chrono::NaiveDate>,
    /// Taken on this day or earlier.
    #[serde(default, deserialize_with = "when::day")]
    #[schemars(with = "Option<String>")]
    pub to: Option<chrono::NaiveDate>,
    /// Photos of this person, by record ID (see find_parties).
    pub party_id: Option<Uuid>,
    /// Photos with a face of this group (see list_photo_people).
    pub face_group_id: Option<Uuid>,
    /// Photos in this group of documents (see list_groups).
    pub group_id: Option<Uuid>,
    pub favorite: Option<bool>,
    /// With or without a position.
    pub located: Option<bool>,
    /// Within these degrees: "west,south,east,north".
    pub bounds: Option<String>,
    /// Pictures of papers instead of photos.
    #[serde(default)]
    pub papers: bool,
    /// Default 50, at most 500.
    pub limit: Option<i64>,
    /// `next` of the page before.
    pub cursor: Option<String>,
}

impl FindPhotosParams {
    fn split(self) -> (PhotoFilter, PhotoPageQuery) {
        let filter = PhotoFilter {
            query: self.query,
            from: self.from,
            to: self.to,
            party_id: self.party_id,
            face_group_id: self.face_group_id,
            album_id: self.group_id,
            favorite: self.favorite,
            located: self.located,
            bounds: self.bounds,
            papers: self.papers,
        };
        let page = PhotoPageQuery {
            limit: self.limit.or(Some(50)),
            cursor: self.cursor,
        };
        (filter, page)
    }
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PhotoIdParams {
    /// ID of the photo, which is also its document ID.
    pub id: Uuid,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ViewPhotoParams {
    /// ID of the photo, which is also its document ID.
    pub id: Uuid,
    /// 2048 pixels instead of 512, for small print and far faces.
    #[serde(default)]
    pub large: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdatePhotosParams {
    /// At most 1000 photos.
    pub ids: Vec<Uuid>,
    pub favorite: Option<bool>,
    /// False for a picture of a paper, which leaves the photo library; true brings one in.
    pub is_photo: Option<bool>,
    /// When it was taken, in local time: "1998-02-03T08:00:00".
    #[serde(default, deserialize_with = "when::time")]
    #[schemars(with = "Option<String>")]
    pub taken_at: Option<chrono::NaiveDateTime>,
    /// Moves the time by so many minutes, for a camera whose clock was wrong.
    pub shift_minutes: Option<i32>,
    /// Where it was taken; search_places turns a name into latitude and longitude.
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    /// Takes the position away, when it is wrong and the right one is not known.
    #[serde(default)]
    pub remove_position: bool,
    /// Goes back to the time and position the file gives.
    #[serde(default)]
    pub reset: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListPhotoPeopleParams {
    /// Only people with a name, or only those without.
    pub named: Option<bool>,
    /// The hidden ones instead of the others.
    #[serde(default)]
    pub hidden: bool,
    /// At least this many photos.
    pub min_photos: Option<i64>,
    /// Default 100, at most 500.
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NamePhotoPersonParams {
    /// Face group ID from list_photo_people.
    pub group_id: Uuid,
    /// The person's record, if there is one.
    pub party_id: Option<Uuid>,
    /// Or their name: finds the record of that name, or makes one.
    pub name: Option<String>,
    /// Takes the name back.
    #[serde(default)]
    pub remove_name: bool,
    /// Hides a passer-by, or shows them again.
    pub hidden: Option<bool>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ComparePhotoPeopleParams {
    /// Face group ID; it is kept when they are the same.
    pub group_id: Uuid,
    pub other_id: Uuid,
    /// True makes them one person, false remembers that they are two.
    pub same: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MovePhotoFacesParams {
    /// Face IDs from get_photo.
    pub face_ids: Vec<Uuid>,
    /// Where they belong: a face group, a person's record, or a name. None of them for somebody
    /// unknown.
    pub group_id: Option<Uuid>,
    pub party_id: Option<Uuid>,
    pub name: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListMapPlacesParams {
    /// Only people, or only organisations.
    pub kind: Option<PartyKind>,
    /// Only the addresses of this record.
    pub party_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PinAddressParams {
    /// The address as the records have it.
    pub address: String,
    /// Leave both out to take the pin away.
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
}

/// Both or neither.
fn position(latitude: Option<f64>, longitude: Option<f64>) -> Result<Option<Position>, ApiError> {
    match (latitude, longitude) {
        (Some(lat), Some(lon)) => Ok(Some(Position { lat, lon })),
        (None, None) => Ok(None),
        _ => Err(ApiError::BadRequest {
            message: "Give both latitude and longitude, or neither".into(),
        }),
    }
}

fn describe_photo(p: &Photo) -> String {
    let place = p.place.as_ref().map(|place| format!(", {place}"));
    let star = if p.favorite { ", favourite" } else { "" };
    let (at, place) = (
        p.taken_at.format("%Y-%m-%d %H:%M"),
        place.unwrap_or_default(),
    );
    format!("{} (ID: {}), {at}{place}{star}", p.name, p.id)
}

fn describe_detail(p: &PhotoDetail) -> String {
    let mut out = describe_photo(&p.photo);
    out.push_str(&format!("\nTime from: {}", p.taken_from));
    if let (Some(lat), Some(lon)) = (p.photo.lat, p.photo.lon) {
        out.push_str(&format!("\nPosition: {lat}, {lon}"));
    }
    if let Some(camera) = &p.camera {
        out.push_str(&format!("\nCamera: {camera}"));
    }
    if let Some(summary) = &p.summary {
        out.push_str(&format!("\n{summary}"));
    }
    for face in &p.faces {
        let who = match &face.person {
            Some(person) => format!("{} (record {})", person.name, person.id),
            None => format!("unknown person (group {})", face.group_id),
        };
        out.push_str(&format!("\nFace {}: {who}", face.id));
    }
    out
}

fn describe_group(g: &FaceGroup) -> String {
    let who = match &g.person {
        Some(person) => format!("{}, record {}", person.name, person.id),
        None => "no name".to_string(),
    };
    format!("{who} (group {}), {} photos", g.id, g.photo_count)
}

fn group_answer(group: Result<FaceGroup, ApiError>) -> Result<CallToolResult, McpError> {
    match group {
        Ok(group) => format::text_and_json(describe_group(&group), &group),
        Err(e) => failure(e),
    }
}

#[tool_router(router = photos_router, vis = "pub(crate)")]
impl ReadurMcp {
    #[tool(
        description = "Find photos by when and where they were taken, who is in them, and any word known about them. Newest first. view_photo shows one.",
        annotations(title = "Find Photos", read_only_hint = true, open_world_hint = false)
    )]
    async fn find_photos(
        &self,
        Parameters(p): Parameters<FindPhotosParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let (filter, page) = p.split();
        match service::list(&self.state, user.id, &filter, &page).await {
            Ok(page) => {
                let mut out = format!("{} photos", page.photos.len());
                for photo in &page.photos {
                    out.push_str(&format!("\n- {}", describe_photo(photo)));
                }
                if let Some(next) = &page.next {
                    out.push_str(&format!("\nMore with cursor {next}"));
                }
                format::text_and_json(out, &page)
            }
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "What is known about a photo: when and where it was taken, with what camera, and the people in it.",
        annotations(title = "Get Photo", read_only_hint = true, open_world_hint = false)
    )]
    async fn get_photo(
        &self,
        Parameters(p): Parameters<PhotoIdParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        match service::load(&self.state, user.id, p.id).await {
            Ok(photo) => format::text_and_json(describe_detail(&photo), &photo),
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "Look at a photo, or at any other image document. Returns the picture itself, upright.",
        annotations(title = "View Photo", read_only_hint = true, open_world_hint = false)
    )]
    async fn view_photo(
        &self,
        Parameters(p): Parameters<ViewPhotoParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let size = if p.large { Size::Large } else { Size::Thumb };
        match service::image(&self.state, user.id, p.id, size).await {
            Ok(jpeg) => Ok(CallToolResult::success(vec![ContentBlock::image(
                Base64::encode_string(&jpeg),
                "image/jpeg",
            )])),
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "Change when or where photos were taken, mark favourites, or move pictures of papers out of the photo library. The files themselves are never changed. Name, labels and groups are changed with the document tools.",
        annotations(
            title = "Update Photos",
            read_only_hint = false,
            // It replaces what was there.
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn update_photos(
        &self,
        Parameters(p): Parameters<UpdatePhotosParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let position = match position(p.latitude, p.longitude) {
            Ok(position) => position,
            Err(e) => return failure(e),
        };
        let change = ChangePhotos {
            ids: p.ids,
            favorite: p.favorite,
            is_photo: p.is_photo,
            taken_at: p.taken_at,
            shift_minutes: p.shift_minutes,
            position,
            remove_position: Some(p.remove_position),
            reset: Some(p.reset),
        };
        match service::change(&self.state, user.id, &change).await {
            Ok(n) => format::text_and_json(
                format!("Changed {n} photos"),
                &serde_json::json!({ "changed": n }),
            ),
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "The people in the photos, as groups of faces: named ones first, then the unknown by how often they appear.",
        annotations(
            title = "List People in Photos",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn list_photo_people(
        &self,
        Parameters(p): Parameters<ListPhotoPeopleParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let query = FaceGroupQuery {
            hidden: p.hidden,
            named: p.named,
            min_photos: p.min_photos,
            limit: p.limit,
            offset: p.offset,
        };
        match service::face_groups(&self.state, user.id, &query).await {
            Ok(page) => {
                let mut out = format!("{} people", page.total);
                for group in &page.groups {
                    out.push_str(&format!("\n- {}", describe_group(group)));
                }
                format::text_and_json(out, &page)
            }
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "Say who a group of faces is. Their photos are linked to the person's record, and later photos of them are recognised. Only use a name the user or a document gave; do not guess from a face.",
        annotations(
            title = "Name Person in Photos",
            read_only_hint = false,
            // It replaces what was there.
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn name_photo_person(
        &self,
        Parameters(p): Parameters<NamePhotoPersonParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let change = ChangeFaceGroup {
            party_id: p.party_id,
            name: p.name,
            remove_name: Some(p.remove_name),
            hidden: p.hidden,
        };
        group_answer(service::change_face_group(&self.state, user.id, p.group_id, &change).await)
    }

    #[tool(
        description = "Pairs of people in the photos who may be one person. Look at a photo of each (find_photos with face_group_id, view_photo), then answer with compare_photo_people; ask the user when it is not clear.",
        annotations(
            title = "List Look-alikes in Photos",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn list_photo_look_alikes(
        &self,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        match service::questions(&self.state, user.id).await {
            Ok(pairs) => {
                let mut out = format!("{} pairs may be one person", pairs.len());
                for pair in &pairs {
                    let (first, second) =
                        (describe_group(&pair.first), describe_group(&pair.second));
                    out.push_str(&format!("\n- {first}; and {second}"));
                }
                format::text_and_json(out, &serde_json::json!({ "pairs": pairs }))
            }
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "Say whether two groups of faces are the same person.",
        annotations(
            title = "Compare People in Photos",
            read_only_hint = false,
            // It replaces what was there.
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn compare_photo_people(
        &self,
        Parameters(p): Parameters<ComparePhotoPeopleParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        if p.same {
            let merged = service::merge_face_groups(&self.state, user.id, p.group_id, p.other_id);
            return group_answer(merged.await);
        }
        match service::set_face_groups_apart(&self.state, user.id, p.group_id, p.other_id).await {
            Ok(()) => Ok(CallToolResult::success(vec![ContentBlock::text(
                "Remembered as two people",
            )])),
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "Move faces that were taken for the wrong person to the right one.",
        annotations(
            title = "Move Faces",
            read_only_hint = false,
            // It replaces what was there.
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn move_photo_faces(
        &self,
        Parameters(p): Parameters<MovePhotoFacesParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let request = MoveFaces {
            face_ids: p.face_ids,
            group_id: p.group_id,
            party_id: p.party_id,
            name: p.name,
        };
        match service::move_faces(&self.state, user.id, &request).await {
            Ok(n) => format::text_and_json(
                format!("Moved {n} faces"),
                &serde_json::json!({ "moved": n }),
            ),
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "Where the addresses, birthplaces and offices in the records of people and organisations are. A position is exact, or somewhere in the street, commune or province the address names.",
        annotations(
            title = "List Places on the Map",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn list_map_places(
        &self,
        Parameters(p): Parameters<ListMapPlacesParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let query = MapPlacesQuery {
            kind: p.kind,
            party_id: p.party_id,
        };
        match map::places(&self.state, user.id, &query).await {
            Ok(found) => {
                let mut out = format!("{} addresses on the map", found.places.len());
                for p in &found.places {
                    let precision = format!("{:?}", p.precision).to_lowercase();
                    out.push_str(&format!(
                        "\n- {} ({}): {}, {}, {} ({precision})",
                        p.party.name, p.field, p.address, p.lat, p.lon
                    ));
                }
                for p in &found.unplaced {
                    out.push_str(&format!("\n- not found: {}, {}", p.party.name, p.address));
                }
                format::text_and_json(out, &found)
            }
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "Find the latitude and longitude of a place or address.",
        annotations(title = "Search Places", read_only_hint = true, open_world_hint = true)
    )]
    async fn search_places(
        &self,
        Parameters(p): Parameters<PlaceSearch>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        Self::caller(&parts)?;
        match map::search(&self.state, &p).await {
            Ok(found) => {
                let mut out = format!("{} places", found.len());
                for f in &found {
                    out.push_str(&format!(
                        "\n- {}: {}, {}",
                        f.label, f.place.lat, f.place.lon
                    ));
                }
                format::text_and_json(out, &serde_json::json!({ "places": found }))
            }
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "Put an address of a record exactly where it is on the map, for every record that has it.",
        annotations(
            title = "Pin Address",
            read_only_hint = false,
            // It replaces what was there.
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn pin_address(
        &self,
        Parameters(p): Parameters<PinAddressParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let pin = match position(p.latitude, p.longitude) {
            Ok(position) => PinAddress {
                address: p.address,
                position,
            },
            Err(e) => return failure(e),
        };
        match map::pin(&self.state, user.id, &pin).await {
            Ok(()) => Ok(CallToolResult::success(vec![ContentBlock::text("Done")])),
            Err(e) => failure(e),
        }
    }
}
