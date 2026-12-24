use chrono::{DateTime, NaiveDate, Utc};
use serde::{
    de::{Error as _, IntoDeserializer},
    Deserialize, Deserializer, Serialize,
};
use ts_rs::TS;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::responses::EnhancedDocumentResponse;

/// Maximum length for comma-separated query parameters (DoS protection)
const MAX_COMMA_SEPARATED_LENGTH: usize = 2000;
/// Maximum number of items in a comma-separated list (DoS protection)
const MAX_COMMA_SEPARATED_ITEMS: usize = 50;
/// Longest window of days a filter takes, a century.
const MAX_DAYS: i32 = 36_525;
/// Longest number or name a filter takes, in characters.
const MAX_FILTER_TEXT: usize = 200;

/// Deserializes a comma-separated string into Vec<String>.
///
/// Handles: "a,b,c" -> vec!["a", "b", "c"]
/// - Trims whitespace from each value
/// - Filters empty values
/// - Returns None if result is empty or input exceeds limits
pub(crate) fn deserialize_comma_separated<'de, D>(
    deserializer: D,
) -> Result<Option<Vec<String>>, D::Error>
where
    D: Deserializer<'de>,
{
    let opt: Option<String> = Option::deserialize(deserializer)?;
    Ok(opt.and_then(|s| split_list(&s, ',')))
}

/// Deserializes a `|`-separated string into Vec<String>, for names, which contain commas ("Bộ Văn
/// hóa, Thể thao và Du lịch"). The limits are those of `deserialize_comma_separated`.
pub(crate) fn deserialize_bar_separated<'de, D>(
    deserializer: D,
) -> Result<Option<Vec<String>>, D::Error>
where
    D: Deserializer<'de>,
{
    let opt: Option<String> = Option::deserialize(deserializer)?;
    Ok(opt.and_then(|s| split_list(&s, '|')))
}

/// Deserializes a comma-separated string into file types; an unknown one is an error.
pub(crate) fn deserialize_file_types<'de, D>(
    deserializer: D,
) -> Result<Option<Vec<FileType>>, D::Error>
where
    D: Deserializer<'de>,
{
    let Some(names) = deserialize_comma_separated(deserializer)? else {
        return Ok(None);
    };
    let types: Result<Vec<FileType>, D::Error> = names
        .iter()
        .map(|name| FileType::deserialize(name.as_str().into_deserializer()))
        .collect();
    types.map(Some)
}

fn split_list(s: &str, separator: char) -> Option<Vec<String>> {
    // DoS protection: reject overly long inputs
    if s.len() > MAX_COMMA_SEPARATED_LENGTH {
        return None;
    }
    let items: Vec<String> = s
        .split(separator)
        .map(|x| x.trim().to_string())
        .filter(|x| !x.is_empty())
        .take(MAX_COMMA_SEPARATED_ITEMS)
        .collect();
    (!items.is_empty()).then_some(items)
}

/// Deserializes a comma-separated string into Vec<Uuid>.
///
/// Unlike `deserialize_comma_separated`, invalid input is an error rather than
/// being silently dropped: an unparseable UUID, an overly long value or too
/// many items all fail deserialization (surfaced as HTTP 400 by the extractor).
pub(crate) fn deserialize_comma_separated_uuids<'de, D>(
    deserializer: D,
) -> Result<Option<Vec<Uuid>>, D::Error>
where
    D: Deserializer<'de>,
{
    let opt: Option<String> = Option::deserialize(deserializer)?;
    let Some(s) = opt else {
        return Ok(None);
    };
    if s.len() > MAX_COMMA_SEPARATED_LENGTH {
        return Err(D::Error::custom("UUID list parameter is too long"));
    }

    let mut ids = Vec::new();
    for part in s.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        if ids.len() >= MAX_COMMA_SEPARATED_ITEMS {
            return Err(D::Error::custom("UUID list parameter has too many items"));
        }
        let id = Uuid::parse_str(part)
            .map_err(|_| D::Error::custom("UUID list parameter contains an invalid UUID"))?;
        ids.push(id);
    }

    Ok(if ids.is_empty() { None } else { Some(ids) })
}

/// Whitelisted columns that document lists and searches can be sorted by.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, TS, schemars::JsonSchema,
)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum DocumentSortField {
    CreatedAt,
    UpdatedAt,
    Filename,
    FileSize,
    OcrStatus,
    MimeType,
    OcrConfidence,
    /// The date the document carries, not the day it was added
    DocumentDate,
    /// Its deadline
    DueDate,
}

impl DocumentSortField {
    /// Every sortable field, in declaration order.
    pub const ALL: [DocumentSortField; 9] = [
        DocumentSortField::CreatedAt,
        DocumentSortField::UpdatedAt,
        DocumentSortField::Filename,
        DocumentSortField::FileSize,
        DocumentSortField::OcrStatus,
        DocumentSortField::MimeType,
        DocumentSortField::OcrConfidence,
        DocumentSortField::DocumentDate,
        DocumentSortField::DueDate,
    ];

    /// What this field sorts by, on a query over `documents`. Only these static
    /// strings ever reach the ORDER BY clause.
    pub fn sql_column(&self) -> &'static str {
        match self {
            DocumentSortField::CreatedAt => "created_at",
            DocumentSortField::UpdatedAt => "updated_at",
            DocumentSortField::Filename => "original_filename",
            DocumentSortField::FileSize => "file_size",
            DocumentSortField::OcrStatus => "ocr_status",
            DocumentSortField::MimeType => "mime_type",
            DocumentSortField::OcrConfidence => "ocr_confidence",
            DocumentSortField::DocumentDate => {
                "(SELECT a.document_date FROM document_details a WHERE a.document_id = documents.id)"
            }
            DocumentSortField::DueDate => {
                "(SELECT a.due_date FROM document_details a WHERE a.document_id = documents.id)"
            }
        }
    }
}

/// Sort direction.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, TS, schemars::JsonSchema,
)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum SortOrder {
    Asc,
    Desc,
}

impl SortOrder {
    pub fn sql(&self) -> &'static str {
        match self {
            SortOrder::Asc => "ASC",
            SortOrder::Desc => "DESC",
        }
    }
}

/// Families of file formats, as people tell them apart.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, TS, schemars::JsonSchema,
)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum FileType {
    Pdf,
    Image,
    /// Text documents, spreadsheets and presentations
    Office,
    Text,
    /// Anything that is none of these
    Other,
}

impl FileType {
    /// Whether a row of `documents` is of this family.
    pub fn sql(&self) -> &'static str {
        match self {
            FileType::Pdf => "mime_type = 'application/pdf'",
            FileType::Image => "mime_type LIKE 'image/%'",
            FileType::Office => {
                "mime_type ~ '^application/(msword|rtf|vnd\\.(ms-|openxmlformats-officedocument\\.|oasis\\.opendocument\\.))'"
            }
            FileType::Text => {
                "(mime_type LIKE 'text/%' OR mime_type IN ('application/json', 'application/xml'))"
            }
            FileType::Other => {
                "mime_type !~ '^(image/|text/|application/(pdf$|json$|xml$|msword|rtf|vnd\\.(ms-|openxmlformats-officedocument\\.|oasis\\.opendocument\\.)))'"
            }
        }
    }
}

/// OCR statuses accepted by the `ocr_status` filter.
pub const FILTERABLE_OCR_STATUSES: [&str; 4] = ["pending", "processing", "completed", "failed"];

/// Filters shared by the document list and search endpoints.
///
/// All values are passed to SQL as bind parameters only.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema, TS, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
#[ts(export)]
pub struct DocumentFilters {
    /// OCR status: pending (also matches documents with no status), processing, completed, failed
    pub ocr_status: Option<String>,
    /// Match any of these MIME types
    pub mime_types: Option<Vec<String>>,
    /// Match any of these families of formats
    pub file_types: Option<Vec<FileType>>,
    /// Match documents carrying any of these label IDs
    pub label_ids: Option<Vec<Uuid>>,
    /// Match documents filed in any of these groups, not counting nested groups
    pub group_ids: Option<Vec<Uuid>>,
    /// Match documents carrying any label with one of these names (legacy `tags` filter)
    pub tags: Option<Vec<String>>,
    /// Match documents ingested from any of these sources
    pub source_ids: Option<Vec<Uuid>>,
    /// Match any of these source types; `direct_upload` also matches documents without a source
    pub source_types: Option<Vec<String>>,
    /// Only documents created at or after this instant
    pub created_from: Option<DateTime<Utc>>,
    /// Only documents created at or before this instant
    pub created_to: Option<DateTime<Utc>>,
    /// Only documents added in the last this many days
    pub added_within_days: Option<i32>,
    /// Match any of these kinds of paper ("Quyết định", "Hóa đơn")
    pub document_types: Option<Vec<String>>,
    /// Match documents issued by any of these people or organisations
    pub correspondents: Option<Vec<String>>,
    /// Match documents signed by any of these people
    pub signers: Option<Vec<String>>,
    /// Match documents whose number contains this; accents and marks between the parts do not count
    pub document_number: Option<String>,
    /// Match documents whose file name contains every one of these words
    pub name: Option<String>,
    /// Only documents that carry this date or a later one
    pub dated_from: Option<NaiveDate>,
    /// Only documents that carry this date or an earlier one
    pub dated_to: Option<NaiveDate>,
    /// Only documents dated in the last this many days, up to today
    pub dated_within_days: Option<i32>,
    /// Only documents with a deadline in the next this many days, today included
    pub due_within_days: Option<i32>,
}

impl DocumentFilters {
    /// Validates filter values that have a closed set of allowed values.
    pub fn validate(&self) -> Result<(), String> {
        if let Some(status) = self.ocr_status.as_deref() {
            if !FILTERABLE_OCR_STATUSES.contains(&status) {
                return Err(format!(
                    "Invalid ocr_status filter; expected one of: {}",
                    FILTERABLE_OCR_STATUSES.join(", ")
                ));
            }
        }
        if let (Some(from), Some(to)) = (self.created_from, self.created_to) {
            if from > to {
                return Err("created_from must not be later than created_to".to_string());
            }
        }
        self.check_paper()?;
        self.check_list_sizes()
    }

    fn check_paper(&self) -> Result<(), String> {
        if let (Some(from), Some(to)) = (self.dated_from, self.dated_to) {
            if from > to {
                return Err("dated_from must not be later than dated_to".to_string());
            }
        }
        for (field, days) in [
            ("added_within_days", self.added_within_days),
            ("dated_within_days", self.dated_within_days),
            ("due_within_days", self.due_within_days),
        ] {
            if days.is_some_and(|days| !(1..=MAX_DAYS).contains(&days)) {
                return Err(format!("{field} must be between 1 and {MAX_DAYS}"));
            }
        }
        for (field, value) in [
            ("document_number", &self.document_number),
            ("name", &self.name),
        ] {
            let Some(value) = value else { continue };
            if value.chars().count() > MAX_FILTER_TEXT {
                return Err(format!(
                    "{field} accepts at most {MAX_FILTER_TEXT} characters"
                ));
            }
            if !value.chars().any(char::is_alphanumeric) {
                return Err(format!("{field} needs a letter or a digit"));
            }
        }
        Ok(())
    }

    /// Every list filter holds at most `MAX_COMMA_SEPARATED_ITEMS` values. REST query strings
    /// are already cut there when parsed; this holds callers that build filters directly (MCP).
    fn check_list_sizes(&self) -> Result<(), String> {
        fn count<T>(v: &Option<Vec<T>>) -> usize {
            v.as_ref().map_or(0, Vec::len)
        }
        let lists = [
            ("mime_types", count(&self.mime_types)),
            ("file_types", count(&self.file_types)),
            ("label_ids", count(&self.label_ids)),
            ("group_ids", count(&self.group_ids)),
            ("tags", count(&self.tags)),
            ("source_ids", count(&self.source_ids)),
            ("source_types", count(&self.source_types)),
            ("document_types", count(&self.document_types)),
            ("correspondents", count(&self.correspondents)),
            ("signers", count(&self.signers)),
        ];
        match lists.iter().find(|(_, n)| *n > MAX_COMMA_SEPARATED_ITEMS) {
            Some((name, _)) => Err(format!(
                "{name} accepts at most {MAX_COMMA_SEPARATED_ITEMS} values"
            )),
            None => Ok(()),
        }
    }

    /// True when at least one filter is set.
    pub fn is_active(&self) -> bool {
        fn non_empty<T>(v: &Option<Vec<T>>) -> bool {
            v.as_ref().is_some_and(|v| !v.is_empty())
        }
        self.ocr_status.is_some()
            || non_empty(&self.mime_types)
            || non_empty(&self.file_types)
            || non_empty(&self.label_ids)
            || non_empty(&self.group_ids)
            || non_empty(&self.tags)
            || non_empty(&self.source_ids)
            || non_empty(&self.source_types)
            || self.created_from.is_some()
            || self.created_to.is_some()
            || self.added_within_days.is_some()
            || self.is_about_the_paper()
    }

    /// True when a filter is set on what a document says of itself: its kind, issuer, number,
    /// signer or date.
    fn is_about_the_paper(&self) -> bool {
        [&self.document_types, &self.correspondents, &self.signers]
            .iter()
            .any(|list| list.as_ref().is_some_and(|v| !v.is_empty()))
            || self.document_number.is_some()
            || self.name.is_some()
            || self.dated_from.is_some()
            || self.dated_to.is_some()
            || self.dated_within_days.is_some()
            || self.due_within_days.is_some()
    }
}

#[derive(Debug, Default, Serialize, Deserialize, ToSchema, TS, IntoParams)]
#[ts(export, optional_fields)]
pub struct SearchRequest {
    /// Search query text (searches both document content and OCR-extracted text)
    #[serde(default)]
    #[ts(optional = nullable)]
    pub query: String,
    /// Filter by specific tags (label names)
    #[serde(default, deserialize_with = "deserialize_comma_separated")]
    #[ts(optional = nullable, type = "string")]
    pub tags: Option<Vec<String>>,
    /// Filter by MIME types (e.g., "application/pdf", "image/png")
    #[serde(default, deserialize_with = "deserialize_comma_separated")]
    #[ts(optional = nullable, type = "string")]
    pub mime_types: Option<Vec<String>>,
    /// Maximum number of results to return (default: 25)
    pub limit: Option<i64>,
    /// Number of results to skip for pagination (default: 0)
    pub offset: Option<i64>,
    /// Whether to include text snippets with search matches (default: true)
    pub include_snippets: Option<bool>,
    /// Approximate length of text snippets in bytes, 1 to 2000 (default: 200)
    pub snippet_length: Option<i32>,
    /// Search algorithm to use (default: simple)
    pub search_mode: Option<SearchMode>,
    /// Column to sort by. When omitted, enhanced search orders by relevance and
    /// basic search orders newest first.
    pub sort_by: Option<DocumentSortField>,
    /// Sort direction (default: desc)
    pub sort_order: Option<SortOrder>,
    /// Filter by OCR status: pending, processing, completed, failed
    pub ocr_status: Option<String>,
    /// Filter by label IDs (comma-separated UUIDs, matches any)
    #[serde(default, deserialize_with = "deserialize_comma_separated_uuids")]
    #[ts(optional = nullable, type = "string")]
    pub label_ids: Option<Vec<Uuid>>,
    /// Filter by group IDs (comma-separated UUIDs, matches any; nested groups are not included)
    #[serde(default, deserialize_with = "deserialize_comma_separated_uuids")]
    #[ts(optional = nullable, type = "string")]
    pub group_ids: Option<Vec<Uuid>>,
    /// Filter by source IDs (comma-separated UUIDs, matches any)
    #[serde(default, deserialize_with = "deserialize_comma_separated_uuids")]
    #[ts(optional = nullable, type = "string")]
    pub source_ids: Option<Vec<Uuid>>,
    /// Filter by source types (comma-separated); `direct_upload` also matches documents without a source
    #[serde(default, deserialize_with = "deserialize_comma_separated")]
    #[ts(optional = nullable, type = "string")]
    pub source_types: Option<Vec<String>>,
    /// Only documents created at or after this RFC 3339 timestamp
    pub created_from: Option<DateTime<Utc>>,
    /// Only documents created at or before this RFC 3339 timestamp
    pub created_to: Option<DateTime<Utc>>,
    /// Only documents added in the last this many days
    pub added_within_days: Option<i32>,
    /// Filter by families of formats: `pdf`, `image`, `office`, `text`, `other` (comma-separated,
    /// matches any)
    #[serde(default, deserialize_with = "deserialize_file_types")]
    #[ts(optional = nullable, type = "string")]
    pub file_types: Option<Vec<FileType>>,
    /// Filter by kind of paper as shown on the document, e.g. `Quyết định` (`|`-separated, matches
    /// any). Case does not count, nor do accents when the value has none.
    #[serde(default, deserialize_with = "deserialize_bar_separated")]
    #[ts(optional = nullable, type = "string")]
    pub document_types: Option<Vec<String>>,
    /// Filter by issuer (`|`-separated, since names contain commas; matches any)
    #[serde(default, deserialize_with = "deserialize_bar_separated")]
    #[ts(optional = nullable, type = "string")]
    pub correspondents: Option<Vec<String>>,
    /// Filter by who signed (`|`-separated, matches any)
    #[serde(default, deserialize_with = "deserialize_bar_separated")]
    #[ts(optional = nullable, type = "string")]
    pub signers: Option<Vec<String>>,
    /// Only documents whose number contains this, e.g. `1953/QĐ-TTg`. Case, accents and the marks
    /// between the parts do not count.
    pub document_number: Option<String>,
    /// Only documents whose file name contains every one of these words
    pub name: Option<String>,
    /// Only documents that carry this date (`YYYY-MM-DD`) or a later one
    pub dated_from: Option<NaiveDate>,
    /// Only documents that carry this date (`YYYY-MM-DD`) or an earlier one
    pub dated_to: Option<NaiveDate>,
    /// Only documents dated in the last this many days, up to today
    pub dated_within_days: Option<i32>,
    /// Only documents with a deadline in the next this many days, today included
    pub due_within_days: Option<i32>,
}

impl SearchRequest {
    /// Collects the filter parameters of this request.
    pub fn filters(&self) -> DocumentFilters {
        DocumentFilters {
            ocr_status: self.ocr_status.clone(),
            mime_types: self.mime_types.clone(),
            label_ids: self.label_ids.clone(),
            group_ids: self.group_ids.clone(),
            tags: self.tags.clone(),
            source_ids: self.source_ids.clone(),
            source_types: self.source_types.clone(),
            created_from: self.created_from,
            created_to: self.created_to,
            added_within_days: self.added_within_days,
            file_types: self.file_types.clone(),
            document_types: self.document_types.clone(),
            correspondents: self.correspondents.clone(),
            signers: self.signers.clone(),
            document_number: self.document_number.clone(),
            name: self.name.clone(),
            dated_from: self.dated_from,
            dated_to: self.dated_to,
            dated_within_days: self.dated_within_days,
            due_within_days: self.due_within_days,
        }
    }
}

#[derive(
    Debug, Clone, Copy, Default, Serialize, Deserialize, ToSchema, TS, schemars::JsonSchema,
)]
#[ts(export)]
pub enum SearchMode {
    /// Simple text search with basic word matching
    #[default]
    #[serde(rename = "simple")]
    Simple,
    /// Exact phrase matching
    #[serde(rename = "phrase")]
    Phrase,
    /// Word-level fuzzy matching: finds documents containing a word (or run
    /// of words) spelled like the query, ranked by how close it is. The
    /// cutoff is the user's fuzzy search threshold; see `FuzzyThreshold`.
    #[serde(rename = "fuzzy")]
    Fuzzy,
    /// Boolean search: `AND` / `&` / adjacency, `OR` / `|`, `NOT` / `!` /
    /// leading `-` (keywords in any case), `( )` grouping, "quoted phrases",
    /// `word:*` / `word*` prefixes and `<->` / `<N>` followed-by. Parsed by
    /// `db::documents::boolean_to_tsquery`; malformed input never errors.
    #[serde(rename = "boolean")]
    Boolean,
}

/// The cutoff of fuzzy search: the minimum pg_trgm `word_similarity` between
/// the query and the closest stretch of a document's text. 1.0 only accepts
/// the query's exact spelling; lower values let more spelling differences
/// through. Comes from the user's `fuzzy_search_threshold` setting.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FuzzyThreshold(f32);

impl FuzzyThreshold {
    /// Used when the user has no setting (or an unusable one). Admits a
    /// one-letter slip in a medium-length word ("invoce" scores about 0.57
    /// against "invoice") while keeping unrelated text out (a long English
    /// document scores about 0.3 against an absent word by chance).
    pub const DEFAULT: f32 = 0.5;
    /// The lowest cutoff applied. Below this nearly every long document
    /// shares enough letter triples with any query to match, so smaller
    /// settings are raised to it.
    pub const MIN: f32 = 0.1;
    /// The highest cutoff: the query's exact spelling.
    pub const MAX: f32 = 1.0;

    /// The cutoff for a stored setting. A missing, non-finite or out-of-range
    /// value (the settings API only accepts 0.0..=1.0) falls back to
    /// `DEFAULT`; values below `MIN` are raised to it.
    pub fn from_setting(setting: Option<f32>) -> Self {
        match setting {
            Some(value) if value.is_finite() && (0.0..=Self::MAX).contains(&value) => {
                Self(value.max(Self::MIN))
            }
            _ => Self(Self::DEFAULT),
        }
    }

    pub fn value(self) -> f32 {
        self.0
    }

    /// The text `pg_trgm.word_similarity_threshold` is set to.
    pub fn setting(self) -> String {
        self.0.to_string()
    }

    /// The cutoff as Postgres holds it once `setting` is applied: a double
    /// parsed from that text (not the widened `f32`, which differs in the
    /// low digits, e.g. 0.57).
    pub fn cutoff(self) -> f64 {
        self.setting().parse().unwrap_or(f64::from(self.0))
    }
}

impl Default for FuzzyThreshold {
    fn default() -> Self {
        Self(Self::DEFAULT)
    }
}

#[derive(Debug, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct SearchResponse {
    pub documents: Vec<EnhancedDocumentResponse>,
    pub total: i64,
    pub query_time_ms: u64,
    pub suggestions: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct FacetItem {
    pub value: String,
    pub count: i64,
}

#[derive(Debug, Default, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct SearchFacetsResponse {
    pub mime_types: Vec<FacetItem>,
    pub tags: Vec<FacetItem>,
    /// Kinds of paper, the commonest first
    pub document_types: Vec<FacetItem>,
    /// Who issued the documents, the commonest first
    pub correspondents: Vec<FacetItem>,
    /// Who signed them, the commonest first
    pub signers: Vec<FacetItem>,
}

/// Number of search matches created in one UTC calendar month
/// (`GET /api/search/timeline`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct MonthCount {
    /// UTC calendar month, `YYYY-MM`
    #[schema(example = "2026-09")]
    pub month: String,
    pub count: i64,
}

#[cfg(test)]
mod sort_filter_tests {
    use super::*;
    use axum::extract::Query;
    use axum::http::Uri;

    fn parse(qs: &str) -> Result<SearchRequest, String> {
        let uri: Uri = format!("/api/search?{}", qs).parse().unwrap();
        Query::<SearchRequest>::try_from_uri(&uri)
            .map(|q| q.0)
            .map_err(|e| e.to_string())
    }

    #[test]
    fn parses_every_sort_field_and_order() {
        let names = [
            ("created_at", DocumentSortField::CreatedAt),
            ("updated_at", DocumentSortField::UpdatedAt),
            ("filename", DocumentSortField::Filename),
            ("file_size", DocumentSortField::FileSize),
            ("ocr_status", DocumentSortField::OcrStatus),
            ("mime_type", DocumentSortField::MimeType),
            ("ocr_confidence", DocumentSortField::OcrConfidence),
            ("document_date", DocumentSortField::DocumentDate),
            ("due_date", DocumentSortField::DueDate),
        ];
        assert_eq!(names.len(), DocumentSortField::ALL.len());
        for (name, field) in names {
            for (dir, order) in [("asc", SortOrder::Asc), ("desc", SortOrder::Desc)] {
                let req = parse(&format!("query=ab&sort_by={}&sort_order={}", name, dir)).unwrap();
                assert_eq!(req.sort_by, Some(field));
                assert_eq!(req.sort_order, Some(order));
            }
        }
    }

    #[test]
    fn rejects_unknown_sort_by() {
        assert!(parse("query=ab&sort_by=file_path").is_err());
        assert!(parse("query=ab&sort_by=created_at%3B%20DROP%20TABLE%20documents").is_err());
        assert!(parse("query=ab&sort_by=CREATED_AT").is_err());
    }

    #[test]
    fn rejects_unknown_sort_order() {
        assert!(parse("query=ab&sort_order=sideways").is_err());
        assert!(parse("query=ab&sort_order=ASC").is_err());
    }

    #[test]
    fn parses_uuid_lists() {
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        let req = parse(&format!("label_ids={},%20{}&source_ids={}", a, b, b)).unwrap();
        assert_eq!(req.label_ids, Some(vec![a, b]));
        assert_eq!(req.source_ids, Some(vec![b]));
        assert!(req.filters().is_active());
    }

    #[test]
    fn rejects_invalid_uuid_in_lists() {
        let a = Uuid::new_v4();
        assert!(parse(&format!("label_ids={},not-a-uuid", a)).is_err());
        assert!(parse("source_ids=123").is_err());
    }

    #[test]
    fn rejects_oversized_uuid_lists() {
        let many: Vec<String> = (0..MAX_COMMA_SEPARATED_ITEMS + 1)
            .map(|_| Uuid::new_v4().to_string())
            .collect();
        assert!(parse(&format!("label_ids={}", many.join(","))).is_err());
    }

    #[test]
    fn parses_filters_and_dates() {
        let req = parse(
            "source_types=direct_upload,webdav&mime_types=application/pdf&ocr_status=completed\
             &created_from=2026-01-01T00:00:00Z&created_to=2026-02-01T00:00:00Z",
        )
        .unwrap();
        let filters = req.filters();
        assert_eq!(
            filters.source_types,
            Some(vec!["direct_upload".to_string(), "webdav".to_string()])
        );
        assert_eq!(
            filters.mime_types,
            Some(vec!["application/pdf".to_string()])
        );
        assert_eq!(
            filters.created_from.unwrap().to_rfc3339(),
            "2026-01-01T00:00:00+00:00"
        );
        assert!(filters.validate().is_ok());
        assert!(parse("created_from=yesterday").is_err());
    }

    #[test]
    fn validate_rejects_unknown_ocr_status_and_inverted_range() {
        let bad_status = DocumentFilters {
            ocr_status: Some("done".to_string()),
            ..Default::default()
        };
        assert!(bad_status.validate().is_err());
        for status in FILTERABLE_OCR_STATUSES {
            let ok = DocumentFilters {
                ocr_status: Some(status.to_string()),
                ..Default::default()
            };
            assert!(ok.validate().is_ok());
        }
        let inverted = DocumentFilters {
            created_from: Some("2026-02-01T00:00:00Z".parse().unwrap()),
            created_to: Some("2026-01-01T00:00:00Z".parse().unwrap()),
            ..Default::default()
        };
        assert!(inverted.validate().is_err());
    }

    #[test]
    fn validate_caps_every_filter_list_at_50_items() {
        let strings = |n: usize| Some((0..n).map(|i| format!("v{i}")).collect::<Vec<_>>());
        let ids = |n: usize| Some((0..n).map(|_| Uuid::new_v4()).collect::<Vec<_>>());
        for n in [50, 51] {
            let cases = [
                DocumentFilters {
                    mime_types: strings(n),
                    ..Default::default()
                },
                DocumentFilters {
                    tags: strings(n),
                    ..Default::default()
                },
                DocumentFilters {
                    source_types: strings(n),
                    ..Default::default()
                },
                DocumentFilters {
                    label_ids: ids(n),
                    ..Default::default()
                },
                DocumentFilters {
                    source_ids: ids(n),
                    ..Default::default()
                },
            ];
            for filters in cases {
                assert_eq!(
                    filters.validate().is_ok(),
                    n == 50,
                    "{n} items: {filters:?}"
                );
            }
        }
    }

    #[test]
    fn empty_request_has_no_filters() {
        let req = parse("query=hello").unwrap();
        assert!(!req.filters().is_active());
        assert_eq!(req.sort_by, None);
    }
}

#[cfg(test)]
mod fuzzy_threshold_tests {
    use super::FuzzyThreshold;

    #[test]
    fn missing_or_unusable_settings_fall_back_to_the_default() {
        for setting in [
            None,
            Some(f32::NAN),
            Some(f32::INFINITY),
            Some(-0.1),
            Some(1.01),
        ] {
            assert_eq!(
                FuzzyThreshold::from_setting(setting).value(),
                FuzzyThreshold::DEFAULT,
                "{setting:?}"
            );
        }
        assert_eq!(FuzzyThreshold::default().value(), FuzzyThreshold::DEFAULT);
    }

    #[test]
    fn valid_settings_are_kept_and_tiny_ones_raised_to_the_floor() {
        assert_eq!(FuzzyThreshold::from_setting(Some(0.7)).value(), 0.7);
        assert_eq!(FuzzyThreshold::from_setting(Some(1.0)).value(), 1.0);
        assert_eq!(
            FuzzyThreshold::from_setting(Some(FuzzyThreshold::MIN)).value(),
            FuzzyThreshold::MIN
        );
        for tiny in [0.0, 0.05] {
            assert_eq!(
                FuzzyThreshold::from_setting(Some(tiny)).value(),
                FuzzyThreshold::MIN,
                "{tiny}"
            );
        }
    }
}
