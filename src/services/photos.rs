//! Rules for photos and the people in them, shared by the REST routes and the MCP tools.

use chrono::{NaiveDate, NaiveDateTime};
use uuid::Uuid;

use super::knowledge::{bad_request, internal};
use crate::{
    db::{
        faces::Destination,
        photos::{Bounds, Cursor},
    },
    errors::ApiError,
    models::photos::{
        ChangeFaceGroup, ChangePhotos, FaceGroup, FaceGroupPage, FaceGroupQuery, FaceQuestion,
        GroupedFace, MoveFaces, PhotoAlbum, PhotoDetail, PhotoFilter, PhotoMonth, PhotoPage,
        PhotoPageQuery, PhotoStatus,
    },
    parties::catalogue::PartyKind,
    photos::{
        faces::models,
        render::{self, Size},
    },
    places,
    utils::bounds::{clamp_page, MAX_BULK_IDS},
    AppState,
};

const MAX_QUESTIONS: usize = 30;

/// "west,south,east,north" in degrees.
pub fn bounds(filter: &PhotoFilter) -> Result<Option<Bounds>, ApiError> {
    let Some(text) = filter.bounds.as_deref() else {
        return Ok(None);
    };
    let numbers: Option<Vec<f64>> = text.split(',').map(|n| n.trim().parse().ok()).collect();
    numbers
        .and_then(|n| Bounds::try_from(n).ok())
        .filter(|b| b.iter().all(|n| n.is_finite()) && b[1] <= b[3])
        .map(Some)
        .ok_or_else(|| bad_request("bounds is west,south,east,north in degrees"))
}

fn cursor(text: &str) -> Option<Cursor> {
    let (taken_at, id) = text.split_once('_')?;
    Some((taken_at.parse().ok()?, id.parse().ok()?))
}

fn in_range(at: NaiveDateTime) -> bool {
    let day = |year| NaiveDate::from_ymd_opt(year, 1, 1);
    day(1826).is_some_and(|d| at.date() >= d) && day(2200).is_some_and(|d| at.date() < d)
}

pub async fn list(
    state: &AppState,
    user_id: Uuid,
    filter: &PhotoFilter,
    page: &PhotoPageQuery,
) -> Result<PhotoPage, ApiError> {
    let (limit, _) = clamp_page(page.limit, None, 100, 500);
    let after = match page.cursor.as_deref() {
        Some(text) => Some(cursor(text).ok_or_else(|| bad_request("Unknown cursor"))?),
        None => None,
    };
    let bounds = bounds(filter)?;
    let mut photos = state
        .db
        .list_photos(user_id, filter, bounds, after, limit + 1)
        .await
        .map_err(|e| internal("list the photos", e))?;
    let more = photos.len() as i64 > limit;
    photos.truncate(limit as usize);
    let next = photos
        .last()
        .filter(|_| more)
        .map(|p| format!("{}_{}", p.taken_at.format("%Y-%m-%dT%H:%M:%S%.f"), p.id));
    Ok(PhotoPage { photos, next })
}

pub async fn months(
    state: &AppState,
    user_id: Uuid,
    filter: &PhotoFilter,
) -> Result<Vec<PhotoMonth>, ApiError> {
    let bounds = bounds(filter)?;
    let months = state.db.photo_months(user_id, filter, bounds).await;
    months.map_err(|e| internal("count the photos", e))
}

pub async fn albums(state: &AppState, user_id: Uuid) -> Result<Vec<PhotoAlbum>, ApiError> {
    let albums = state.db.photo_albums(user_id).await;
    albums.map_err(|e| internal("list the albums", e))
}

pub async fn load(state: &AppState, user_id: Uuid, id: Uuid) -> Result<PhotoDetail, ApiError> {
    let found = state.db.photo(user_id, id).await;
    let (photo, extra, faces) = found
        .map_err(|e| internal("load the photo", e))?
        .ok_or(ApiError::NotFound)?;
    Ok(PhotoDetail {
        photo,
        is_photo: extra.is_photo,
        taken_from: extra.taken_from,
        location_from: extra.location_from,
        country: extra.country,
        camera: extra.camera,
        details: extra.details,
        file_size: extra.file_size,
        mime_type: extra.mime_type,
        summary: extra.summary,
        error: extra.error,
        faces,
        faces_read: extra.faces_read,
    })
}

pub async fn change(
    state: &AppState,
    user_id: Uuid,
    change: &ChangePhotos,
) -> Result<u64, ApiError> {
    if change.ids.is_empty() || change.ids.len() > MAX_BULK_IDS {
        return Err(bad_request(format!(
            "Between 1 and {MAX_BULK_IDS} photos can be changed at once"
        )));
    }
    if change.taken_at.is_some_and(|at| !in_range(at)) {
        return Err(bad_request("taken_at is not a time a photo can be from"));
    }
    // Ten years either way: more than any camera's clock is off by.
    if change
        .shift_minutes
        .is_some_and(|m| m.unsigned_abs() > 5_300_000)
    {
        return Err(bad_request("shift_minutes is too large"));
    }
    if change.position.is_some() && change.remove_position.unwrap_or_default() {
        return Err(bad_request("Set a position or remove it, not both"));
    }
    if change.shift_minutes.is_some() && change.taken_at.is_none() {
        let unknown = state.db.time_unknown(user_id, &change.ids).await;
        if unknown.map_err(|e| internal("load the photos", e))? {
            return Err(ApiError::Conflict {
                message: "Some of these photos are still being read; try again in a moment".into(),
            });
        }
    }
    let place = match change.position {
        Some(p) if !places::is_position(p.lat, p.lon) => {
            return Err(bad_request("position is not on the earth"));
        }
        Some(p) => places::near(p.lat, p.lon),
        None => None,
    };
    let changed = state
        .db
        .change_photos(user_id, change, place.as_ref())
        .await
        .map_err(|e| internal("change the photos", e))?;
    if changed == 0 {
        return Err(ApiError::NotFound);
    }
    Ok(changed)
}

pub async fn status(state: &AppState, user_id: Uuid) -> Result<PhotoStatus, ApiError> {
    let installed = models::installed(&state.config.media.models_path);
    let status = state.db.photo_status(user_id, installed).await;
    status.map_err(|e| internal("count the photos", e))
}

/// The photo in one size, as JPEG.
pub async fn image(
    state: &AppState,
    user_id: Uuid,
    id: Uuid,
    size: Size,
) -> Result<Vec<u8>, ApiError> {
    let path = state
        .db
        .photo_file(user_id, id)
        .await
        .map_err(|e| internal("load the photo", e))?
        .ok_or(ApiError::NotFound)?;
    render::rendition(&state.file_service, id, &path, size)
        .await
        .map_err(|e| {
            tracing::warn!("Picture {id} not shown: {e:#}");
            ApiError::NotFound
        })
}

/// A face, cut out of its photo, as JPEG.
pub async fn face_image(state: &AppState, user_id: Uuid, id: Uuid) -> Result<Vec<u8>, ApiError> {
    let failed = |e| internal("show the face", e);
    let (photo, path, area) = state
        .db
        .face(user_id, id)
        .await
        .map_err(failed)?
        .ok_or(ApiError::NotFound)?;
    let picture = render::rendition(&state.file_service, photo, &path, Size::Large)
        .await
        .map_err(failed)?;
    tokio::task::spawn_blocking(move || render::portrait(&picture, area))
        .await
        .map_err(|e| failed(e.into()))?
        .map_err(failed)
}

pub async fn face_groups(
    state: &AppState,
    user_id: Uuid,
    query: &FaceGroupQuery,
) -> Result<FaceGroupPage, ApiError> {
    let (limit, offset) = clamp_page(query.limit, query.offset, 100, 500);
    let (groups, total) = state
        .db
        .list_face_groups(user_id, query, limit, offset)
        .await
        .map_err(|e| internal("list the people", e))?;
    Ok(FaceGroupPage { groups, total })
}

async fn face_group(state: &AppState, user_id: Uuid, id: Uuid) -> Result<FaceGroup, ApiError> {
    let groups = state.db.face_groups(user_id, &[id]).await;
    let mut groups = groups.map_err(|e| internal("load the person", e))?;
    groups.pop().ok_or(ApiError::NotFound)
}

pub async fn faces_of_group(
    state: &AppState,
    user_id: Uuid,
    id: Uuid,
    limit: Option<i64>,
    offset: Option<i64>,
) -> Result<Vec<GroupedFace>, ApiError> {
    let (limit, offset) = clamp_page(limit, offset, 200, 1000);
    face_group(state, user_id, id).await?;
    let faces = state.db.faces_of_group(user_id, id, limit, offset).await;
    faces.map_err(|e| internal("list the faces", e))
}

/// The person's record `party_id`, or the one called `name`, made when there is none.
async fn person(
    state: &AppState,
    user_id: Uuid,
    party_id: Option<Uuid>,
    name: Option<&str>,
) -> Result<Option<Uuid>, ApiError> {
    let failed = |e| internal("load the record", e);
    if let Some(id) = party_id {
        let header = state.db.party_header(user_id, id).await.map_err(failed)?;
        let header = header.ok_or(ApiError::NotFound)?;
        if PartyKind::parse(&header.kind) != Some(PartyKind::Person) {
            return Err(bad_request(
                "A face belongs to a person, not an organisation",
            ));
        }
        return Ok(Some(header.id));
    }
    let Some(name) = name.map(str::trim).filter(|n| !n.is_empty()) else {
        return Ok(None);
    };
    let known = state
        .db
        .parties_named(user_id, PartyKind::Person, name)
        .await;
    match known.map_err(failed)?.as_slice() {
        [] => {
            let made = super::parties::create(state, user_id, PartyKind::Person, name, Vec::new());
            Ok(Some(made.await?.id))
        }
        [one] => Ok(Some(*one)),
        _ => Err(ApiError::Conflict {
            message: "Several people have this name; choose one of the records".into(),
        }),
    }
}

pub async fn change_face_group(
    state: &AppState,
    user_id: Uuid,
    id: Uuid,
    change: &ChangeFaceGroup,
) -> Result<FaceGroup, ApiError> {
    let failed = |e| internal("change the person", e);
    let id = face_group(state, user_id, id).await?.id;
    if change.remove_name.unwrap_or_default() {
        let changed = state.db.name_face_group(user_id, id, None).await;
        changed.map_err(failed)?;
    } else if let Some(party) =
        person(state, user_id, change.party_id, change.name.as_deref()).await?
    {
        let changed = state.db.name_face_group(user_id, id, Some(party)).await;
        changed.map_err(failed)?;
    }
    if let Some(hidden) = change.hidden {
        let changed = state.db.hide_face_group(user_id, id, hidden).await;
        changed.map_err(failed)?;
    }
    face_group(state, user_id, id).await
}

pub async fn merge_face_groups(
    state: &AppState,
    user_id: Uuid,
    id: Uuid,
    other: Uuid,
) -> Result<FaceGroup, ApiError> {
    let merged = state.db.merge_face_groups(user_id, id, other).await;
    if !merged.map_err(|e| internal("merge the people", e))? {
        return Err(ApiError::NotFound);
    }
    face_group(state, user_id, id).await
}

pub async fn set_face_groups_apart(
    state: &AppState,
    user_id: Uuid,
    id: Uuid,
    other: Uuid,
) -> Result<(), ApiError> {
    let apart = state.db.set_face_groups_apart(user_id, id, other).await;
    match apart.map_err(|e| internal("tell the people apart", e))? {
        true => Ok(()),
        false => Err(ApiError::NotFound),
    }
}

pub async fn questions(state: &AppState, user_id: Uuid) -> Result<Vec<FaceQuestion>, ApiError> {
    let failed = |e| internal("compare the people", e);
    let pairs = state.db.face_questions(user_id, MAX_QUESTIONS).await;
    let pairs = pairs.map_err(failed)?;
    let ids: Vec<Uuid> = pairs.iter().flat_map(|(a, b)| [*a, *b]).collect();
    let groups = state.db.face_groups(user_id, &ids).await.map_err(failed)?;
    let find = |id: Uuid| groups.iter().find(|g| g.id == id).cloned();
    Ok(pairs
        .into_iter()
        .filter_map(|(a, b)| {
            Some(FaceQuestion {
                first: find(a)?,
                second: find(b)?,
            })
        })
        .collect())
}

pub async fn move_faces(
    state: &AppState,
    user_id: Uuid,
    request: &MoveFaces,
) -> Result<u64, ApiError> {
    if request.face_ids.is_empty() || request.face_ids.len() > MAX_BULK_IDS {
        return Err(bad_request(format!(
            "Between 1 and {MAX_BULK_IDS} faces can be moved at once"
        )));
    }
    let to = match request.group_id {
        Some(group) => Destination::Group(group),
        None => person(state, user_id, request.party_id, request.name.as_deref())
            .await?
            .map_or(Destination::Unknown, Destination::Party),
    };
    let moved = state.db.move_faces(user_id, &request.face_ids, to).await;
    match moved.map_err(|e| internal("move the faces", e))? {
        Some(moved) if moved > 0 => Ok(moved),
        _ => Err(ApiError::NotFound),
    }
}

pub async fn set_face_recognition(
    state: &AppState,
    user_id: Uuid,
    enabled: bool,
) -> Result<PhotoStatus, ApiError> {
    let set = state.db.set_face_recognition(user_id, enabled).await;
    set.map_err(|e| internal("change the setting", e))?;
    status(state, user_id).await
}

pub async fn delete_faces(state: &AppState, user_id: Uuid) -> Result<u64, ApiError> {
    let deleted = state.db.delete_faces(user_id).await;
    deleted.map_err(|e| internal("delete the faces", e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cursor_is_a_time_and_a_photo() {
        let id = Uuid::from_u128(7);
        let at = "2024-05-15T14:30:22".parse().unwrap();
        assert_eq!(cursor(&format!("2024-05-15T14:30:22_{id}")), Some((at, id)));
        assert_eq!(cursor("2024-05-15T14:30:22"), None);
        assert_eq!(cursor("yesterday_me"), None);
    }

    #[test]
    fn bounds_are_four_numbers() {
        let read = |text: &str| {
            bounds(&PhotoFilter {
                bounds: Some(text.into()),
                ..Default::default()
            })
        };
        assert_eq!(
            read("105.7,20.9,106,21.1").unwrap(),
            Some([105.7, 20.9, 106.0, 21.1])
        );
        // Across the date line.
        assert!(read("170,-20,-170,20").is_ok());
        for wrong in ["", "1,2,3", "1,2,3,x", "0,10,1,5", "NaN,0,1,1"] {
            assert!(read(wrong).is_err(), "{wrong}");
        }
        assert_eq!(bounds(&PhotoFilter::default()).unwrap(), None);
    }
}
