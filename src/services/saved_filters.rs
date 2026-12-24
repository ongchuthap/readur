//! Rules for filters kept under a name, shared by the REST routes and the MCP tools.

use futures::{stream, StreamExt};
use uuid::Uuid;

use crate::{
    db::saved_filters::{FilterWrite, MAX_SAVED_FILTERS},
    errors::ApiError,
    models::{
        saved_filter::{CreateSavedFilter, SavedFilter, SavedQuery, UpdateSavedFilter},
        SearchRequest, SearchResponse, User,
    },
    services::{
        knowledge::{bad_request, internal, one_line_name},
        search::{fuzzy_threshold_for, run_enhanced_search, validate_search_request},
    },
    AppState,
};

/// How many filters are counted at the same time.
const COUNTED_AT_ONCE: usize = 4;

fn filter_name(name: &str) -> Result<String, ApiError> {
    one_line_name(name, "filter").map_err(bad_request)
}

/// A filter must be one a search accepts, or it could never be opened again, and one the library
/// can show.
pub fn check_query(query: &SavedQuery) -> Result<(), ApiError> {
    let filters = &query.filters;
    if filters.mime_types.is_some() || filters.tags.is_some() {
        return Err(bad_request(
            "The filter takes file_types rather than mime_types, and label_ids rather than tags",
        ));
    }
    if filters.group_ids.as_ref().is_some_and(|ids| ids.len() > 1) {
        return Err(bad_request("The filter takes one group"));
    }
    if query.text.trim().is_empty() && !query.filters.is_active() {
        return Err(bad_request(
            "The filter needs words to search for or at least one filter",
        ));
    }
    validate_search_request(&query.request(1, 0)).map_err(|e| bad_request(e.to_string()))
}

fn saved(outcome: FilterWrite) -> Result<SavedFilter, ApiError> {
    match outcome {
        FilterWrite::Saved(filter) => Ok(filter),
        FilterWrite::NotFound => Err(ApiError::NotFound),
        FilterWrite::NameTaken => Err(ApiError::Conflict {
            message: "A saved filter with this name already exists".into(),
        }),
        FilterWrite::TooMany => Err(bad_request(format!(
            "At most {MAX_SAVED_FILTERS} filters can be saved"
        ))),
    }
}

/// The same filter with how many documents match it now. A filter that cannot be counted is still
/// listed: hiding it would look like losing it.
async fn counted(state: &AppState, user: &User, mut filter: SavedFilter) -> SavedFilter {
    let request = filter.query.request(1, 0);
    let count = async {
        let fuzzy = fuzzy_threshold_for(state, user, &request).await?;
        state
            .db
            .count_search_documents(user.id, user.role, &request, fuzzy)
            .await
    };
    match count.await {
        Ok(count) => filter.document_count = Some(count),
        Err(e) => tracing::warn!("Could not count saved filter {}: {e:#}", filter.id),
    }
    filter
}

pub async fn list(state: &AppState, user: &User) -> Result<Vec<SavedFilter>, ApiError> {
    let filters = state.db.list_saved_filters(user.id).await;
    let filters = filters.map_err(|e| internal("list saved filters", e))?;
    Ok(stream::iter(filters)
        .map(|filter| counted(state, user, filter))
        .buffered(COUNTED_AT_ONCE)
        .collect()
        .await)
}

pub async fn create(
    state: &AppState,
    user: &User,
    new: CreateSavedFilter,
) -> Result<SavedFilter, ApiError> {
    let name = filter_name(&new.name)?;
    check_query(&new.query)?;
    let outcome = state
        .db
        .create_saved_filter(user.id, &name, &new.query)
        .await;
    let filter = saved(outcome.map_err(|e| internal("save the filter", e))?)?;
    Ok(counted(state, user, filter).await)
}

pub async fn update(
    state: &AppState,
    user: &User,
    id: Uuid,
    change: UpdateSavedFilter,
) -> Result<SavedFilter, ApiError> {
    let name = change.name.as_deref().map(filter_name).transpose()?;
    if let Some(query) = &change.query {
        check_query(query)?;
    }
    let outcome = state
        .db
        .update_saved_filter(user.id, id, name.as_deref(), change.query.as_ref())
        .await;
    let filter = saved(outcome.map_err(|e| internal("change the filter", e))?)?;
    Ok(counted(state, user, filter).await)
}

/// The documents a saved filter finds now, with the search that found them, or a 404.
pub async fn documents(
    state: &AppState,
    user: &User,
    id: Uuid,
    limit: i64,
    offset: i64,
) -> Result<(SearchRequest, SearchResponse), ApiError> {
    let filter = state.db.saved_filter(user.id, id).await;
    let filter = filter
        .map_err(|e| internal("load the filter", e))?
        .ok_or(ApiError::NotFound)?;
    let request = filter.query.request(limit, offset);
    let found = run_enhanced_search(state, user, &request).await;
    found
        .map(|found| (request, found))
        .map_err(|e| bad_request(e.to_string()))
}
