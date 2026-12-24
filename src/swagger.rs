use axum::Router;
use std::sync::Arc;
use utoipa::openapi::security::{Http, HttpAuthScheme, SecurityScheme};
use utoipa::{Modify, OpenApi};
use utoipa_swagger_ui::SwaggerUi;

use crate::{
    models::label::{
        BulkUpdateRequest as LabelBulkUpdateRequest, CreateLabel, Label, LabelAssignment,
        LabelQuery, UpdateLabel,
    },
    models::source::{
        WebDAVConnectionResult, WebDAVCrawlEstimate, WebDAVSyncStatus, WebDAVTestConnection,
    },
    models::{
        BulkDeleteResponse, CreateNotification, CreateProcessedImage, CreateSource, CreateUser,
        DayCount, DocumentDuplicatesResponse, DocumentFilters, DocumentListResponse,
        DocumentOcrResponse, DocumentOperationResponse, DocumentResponse, DocumentSortField,
        EnhancedDocumentResponse, FacetItem, HighlightRange, IgnoredFileResponse,
        IgnoredFilesQuery, LocalFolderSourceConfig, LoginRequest, LoginResponse, MonthCount,
        Notification, NotificationSummary, PaginationInfo, ProcessedImage, S3SourceConfig,
        SearchFacetsResponse, SearchMode, SearchRequest, SearchResponse, SearchSnippet,
        SettingsResponse, SortOrder, Source, SourceArrivals, SourceResponse, SourceWithStats,
        UpdateSettings, UpdateSource, UpdateUser, UploadOptions, UserResponse, WebDAVSourceConfig,
    },
    routes::{
        documents::BulkDeleteRequest,
        metrics::{
            DatabaseMetrics, DocumentMetrics, GeneralSystemMetrics, OcrMetrics, SystemMetrics,
            UserMetrics,
        },
    },
    AppState,
};

#[derive(OpenApi)]
#[openapi(
    paths(
        // Auth endpoints
        crate::routes::auth::register,
        crate::routes::auth::login,
        crate::routes::auth::me,
        crate::routes::auth::oidc_login,
        crate::routes::auth::oidc_callback,
        // Document endpoints
        crate::routes::documents::crud::upload_document,
        crate::routes::documents::crud::upload_options,
        crate::routes::documents::crud::list_documents,
        crate::routes::documents::crud::get_document_by_id,
        crate::routes::documents::crud::delete_document,
        crate::routes::documents::bulk::bulk_delete_documents,
        crate::routes::documents::crud::download_document,
        crate::routes::documents::crud::view_document,
        crate::routes::documents::debug::get_document_thumbnail,
        crate::routes::documents::ocr::get_document_ocr,
        crate::routes::documents::debug::get_processed_image,
        crate::routes::documents::ocr::retry_ocr,
        crate::routes::documents::ocr::cancel_ocr,
        crate::routes::documents::debug::get_document_debug_info,
        crate::routes::documents::failed::get_failed_ocr_documents,
        crate::routes::documents::failed::view_failed_document,
        crate::routes::documents::bulk::delete_low_confidence_documents,
        crate::routes::documents::bulk::delete_failed_ocr_documents,
        crate::routes::documents::crud::get_user_duplicates,
        crate::routes::likeness::get_similar_documents,
        crate::routes::likeness::list_near_duplicates,
        crate::routes::likeness::decide_near_duplicate,
        // Labels endpoints
        crate::routes::labels::get_labels,
        crate::routes::labels::create_label,
        crate::routes::labels::get_label,
        crate::routes::labels::update_label,
        crate::routes::labels::delete_label,
        crate::routes::labels::get_document_labels,
        crate::routes::labels::update_document_labels,
        crate::routes::labels::add_document_label,
        crate::routes::labels::remove_document_label,
        crate::routes::labels::bulk_update_document_labels,
        crate::routes::label_learning::get_label_learning,
        crate::routes::label_learning::set_label_learning,
        crate::routes::label_learning::learn_labels_again,
        crate::routes::label_learning::get_label_suggestions,
        crate::routes::label_learning::refuse_label_suggestion,
        // Group and knowledge endpoints
        crate::routes::groups::list_groups,
        crate::routes::groups::create_group,
        crate::routes::groups::update_group,
        crate::routes::groups::delete_group,
        crate::routes::groups::add_group_documents,
        crate::routes::groups::remove_group_document,
        crate::routes::rules::list_rules,
        crate::routes::rules::create_rule,
        crate::routes::rules::preview_rule,
        crate::routes::rules::update_rule,
        crate::routes::rules::delete_rule,
        crate::routes::rules::run_rule,
        crate::routes::saved_filters::list_saved_filters,
        crate::routes::saved_filters::create_saved_filter,
        crate::routes::saved_filters::update_saved_filter,
        crate::routes::saved_filters::delete_saved_filter,
        crate::routes::saved_filters::saved_filter_documents,
        crate::routes::trash::list_trash,
        crate::routes::trash::restore_document,
        crate::routes::trash::restore_documents,
        crate::routes::trash::purge_document,
        crate::routes::trash::purge_documents,
        crate::routes::trash::empty_trash,
        crate::routes::library::get_library_check,
        crate::routes::library::start_library_check,
        crate::routes::library::stop_library_check,
        crate::routes::library::list_findings,
        crate::routes::library::replace_file,
        crate::routes::library::accept_file,
        crate::routes::library::remove_left_over,
        crate::routes::knowledge::get_analysis_status,
        crate::routes::knowledge::analyze_all,
        crate::routes::knowledge::get_training_data,
        crate::routes::knowledge::get_document_knowledge,
        crate::routes::knowledge::update_document_knowledge,
        crate::routes::knowledge::analyze_document,
        crate::routes::knowledge::create_document_link,
        crate::routes::knowledge::delete_document_link,
        crate::routes::knowledge::list_providers,
        crate::routes::knowledge::create_provider,
        crate::routes::knowledge::update_provider,
        crate::routes::knowledge::delete_provider,
        crate::routes::knowledge::test_provider,
        // People and organisations
        crate::routes::parties::list_parties,
        crate::routes::parties::create_party,
        crate::routes::parties::get_party_catalogue,
        crate::routes::parties::list_account_services,
        crate::routes::parties::recognise_account,
        crate::routes::parties::list_contact_accounts,
        crate::routes::parties::list_party_dates,
        crate::routes::parties::get_party_review,
        crate::routes::parties::settle_party_mention,
        crate::routes::parties::export_parties,
        crate::routes::parties::import_parties,
        crate::routes::parties::decide_party_facts,
        crate::routes::parties::update_party_fact,
        crate::routes::parties::delete_party_fact,
        crate::routes::parties::get_document_parties,
        crate::routes::parties::link_document_party,
        crate::routes::parties::unlink_document_party,
        crate::routes::parties::get_party,
        crate::routes::parties::rename_party,
        crate::routes::parties::delete_party,
        crate::routes::parties::list_party_documents,
        crate::routes::parties::add_party_fact,
        crate::routes::parties::merge_party,
        crate::routes::parties::separate_party,
        crate::routes::parties::mark_party_distinct,
        crate::routes::linking::get_party_around,
        crate::routes::linking::get_party_family,
        crate::routes::linking::get_party_mentions,
        crate::routes::linking::get_party_connection,
        crate::routes::linking::get_link_evidence,
        crate::routes::linking::get_party_clusters,
        crate::routes::linking::get_document_around,
        crate::routes::linking::get_document_names,
        crate::routes::linking::resolve_names,
        crate::routes::linking::get_self_party,
        crate::routes::linking::set_self_party,
        crate::routes::linking::get_linking,
        crate::routes::linking::set_linking,
        crate::routes::linking::set_party_diagram,
        crate::routes::photos::list_photos,
        crate::routes::photos::change_photos,
        crate::routes::photos::list_photo_months,
        crate::routes::photos::list_photo_albums,
        crate::routes::photos::get_photo_status,
        crate::routes::photos::get_photo,
        crate::routes::photos::get_photo_image,
        crate::routes::faces::delete_faces,
        crate::routes::faces::list_face_groups,
        crate::routes::faces::change_face_group,
        crate::routes::faces::list_group_faces,
        crate::routes::faces::merge_face_groups,
        crate::routes::faces::mark_face_groups_distinct,
        crate::routes::faces::list_face_questions,
        crate::routes::faces::move_faces,
        crate::routes::faces::get_face_image,
        crate::routes::faces::change_face_settings,
        crate::routes::map::get_map_config,
        crate::routes::map::list_map_photos,
        crate::routes::map::list_map_places,
        crate::routes::map::search_places,
        crate::routes::map::pin_address,
        crate::routes::map::get_map_tile,
        // Search endpoints
        crate::routes::search::search_documents,
        crate::routes::search::enhanced_search_documents,
        crate::routes::search::get_search_facets,
        crate::routes::search::search_timeline,
        // Settings endpoints
        crate::routes::settings::get_settings,
        crate::routes::settings::update_settings,
        // User endpoints
        crate::routes::users::list_users,
        crate::routes::users::create_user,
        crate::routes::users::get_user,
        crate::routes::users::update_user,
        crate::routes::users::delete_user,
        // Queue endpoints
        crate::routes::queue::get_queue_stats,
        crate::routes::queue::requeue_failed,
        crate::routes::queue::enqueue_pending_documents,
        crate::routes::queue::get_ocr_status,
        crate::routes::queue::pause_ocr_processing,
        crate::routes::queue::resume_ocr_processing,
        // Metrics endpoints
        crate::routes::metrics::get_system_metrics,
        crate::routes::prometheus_metrics::get_prometheus_metrics,
        // Notifications endpoints
        crate::routes::notifications::get_notifications,
        crate::routes::notifications::get_notification_summary,
        crate::routes::notifications::mark_notification_read,
        crate::routes::notifications::mark_all_notifications_read,
        crate::routes::notifications::delete_notification,
        crate::routes::notifications::delete_all_notifications,
        // Sources endpoints
        crate::routes::sources::crud::list_sources,
        crate::routes::sources::arrivals::get_source_arrivals,
        crate::routes::sources::crud::create_source,
        crate::routes::sources::crud::get_source,
        crate::routes::sources::crud::update_source,
        crate::routes::sources::crud::delete_source,
        crate::routes::sources::sync::trigger_sync,
        crate::routes::sources::sync::stop_sync,
        crate::routes::sources::deep_scan::trigger_deep_scan,
        crate::routes::sources::progress_ws::sync_progress_websocket,
        crate::routes::sources::sync::get_sync_status,
        crate::routes::sources::validation::test_connection,
        crate::routes::sources::validation::validate_source,
        crate::routes::sources::estimation::estimate_crawl,
        crate::routes::sources::estimation::estimate_crawl_with_config,
        crate::routes::sources::validation::test_connection_with_config,
        // WebDAV endpoints
        crate::routes::webdav::start_webdav_sync,
        crate::routes::webdav::cancel_webdav_sync,
        crate::routes::webdav::get_webdav_sync_status,
        crate::routes::webdav::test_webdav_connection,
        crate::routes::webdav::estimate_webdav_crawl,
        // OCR endpoints
        crate::routes::ocr::get_available_languages,
        crate::ocr::api::health_check,
        // Ignored files endpoints
        crate::routes::ignored_files::list_ignored_files,
        crate::routes::ignored_files::get_ignored_file,
        crate::routes::ignored_files::delete_ignored_file,
        crate::routes::ignored_files::bulk_delete_ignored_files,
        crate::routes::ignored_files::get_ignored_files_stats,
        // Session endpoints
        crate::routes::auth::get_auth_config,
        crate::routes::auth::logout,
        crate::routes::auth::change_password,
        crate::routes::auth::oidc_exchange,
        // OCR retry endpoints
        crate::routes::documents_ocr_retry::bulk_retry_ocr,
        crate::routes::documents_ocr_retry::get_document_retry_history,
        crate::routes::documents_ocr_retry::get_ocr_retry_stats,
        crate::routes::documents_ocr_retry::get_retry_recommendations,
        crate::routes::documents::failed::get_failed_documents,
        // Source error endpoints
        crate::routes::source_errors::list_source_failures,
        crate::routes::source_errors::get_failure_stats,
        crate::routes::source_errors::get_retry_candidates,
        crate::routes::source_errors::get_source_failure,
        crate::routes::source_errors::retry_source_failure,
        crate::routes::source_errors::exclude_source_failure,
        crate::routes::source_errors::resolve_source_failure,
        crate::routes::source_errors::list_source_type_failures,
        crate::routes::source_errors::get_source_type_stats,
        // WebDAV scan failure endpoints
        crate::routes::webdav_scan_failures::list_scan_failures,
        crate::routes::webdav_scan_failures::get_scan_failure,
        crate::routes::webdav_scan_failures::retry_scan_failure,
        crate::routes::webdav_scan_failures::exclude_scan_failure,
        crate::routes::webdav_scan_failures::get_retry_candidates,
        // Settings and user watch directories
        crate::routes::settings::get_server_configuration,
        crate::routes::users::get_user_watch_directory,
        crate::routes::users::create_user_watch_directory,
        crate::routes::users::delete_user_watch_directory,
        // Health check
        crate::health_check,
    ),
    components(
        schemas(
            CreateUser, LoginRequest, LoginResponse, UserResponse, UpdateUser, UploadOptions,
            DocumentResponse, SearchRequest, SearchResponse, EnhancedDocumentResponse,
            SettingsResponse, UpdateSettings, SearchMode, SearchSnippet, HighlightRange,
            DocumentSortField, SortOrder, DocumentFilters, MonthCount, SourceArrivals, DayCount,
            FacetItem, SearchFacetsResponse, Notification, NotificationSummary, CreateNotification,
            Source, SourceResponse, CreateSource, UpdateSource, SourceWithStats,
            WebDAVSourceConfig, LocalFolderSourceConfig, S3SourceConfig,
            WebDAVCrawlEstimate, WebDAVTestConnection, WebDAVConnectionResult, WebDAVSyncStatus,
            ProcessedImage, CreateProcessedImage, IgnoredFileResponse, IgnoredFilesQuery,
            crate::routes::ignored_files::BulkDeleteIgnoredFilesRequest,
            crate::routes::ignored_files::IgnoredFilesStats,
            crate::routes::ignored_files::SourceTypeCount,
            SystemMetrics, DatabaseMetrics, OcrMetrics, DocumentMetrics, UserMetrics, GeneralSystemMetrics,
            // Labels schemas
            Label, CreateLabel, UpdateLabel, LabelAssignment, LabelQuery, LabelBulkUpdateRequest,
            // Document schemas
            BulkDeleteRequest, DocumentListResponse, DocumentOcrResponse, DocumentOperationResponse,
            BulkDeleteResponse, PaginationInfo, DocumentDuplicatesResponse, crate::routes::documents::RetryOcrRequest,
            crate::routes::documents::RetryOcrResponse,
            crate::routes::documents::CancelOcrResponse,
            // OCR schemas
            crate::models::AvailableLanguagesResponse, crate::models::LanguageInfo,
            crate::ocr::api::OcrHealthResponse, crate::errors::ApiErrorBody,
            // Sync progress schemas
            crate::services::sync_progress_tracker::SyncProgressInfo
        )
    ),
    tags(
        (name = "auth", description = "Authentication endpoints"),
        (name = "documents", description = "Document management endpoints"),
        (name = "groups", description = "Nested groups of shortcuts to documents"),
        (name = "saved filters", description = "Filters kept under a name: groups that fill themselves"),
        (name = "trash", description = "Deleted documents, which can be restored for a while"),
        (name = "library", description = "Whether every stored file is there and undamaged"),
        (name = "parties", description = "People and organisations, what is known about them, and their documents"),
        (name = "photos", description = "The photo library: when and where each photo was taken"),
        (name = "faces", description = "The people in photos, recognised on this server"),
        (name = "map", description = "Photos and addresses on the map"),
        (name = "knowledge", description = "Document names, metadata, links and AI analysis"),
        (name = "labels", description = "Document labeling and categorization endpoints"),
        (name = "search", description = "Document search endpoints"),
        (name = "settings", description = "User settings endpoints"),
        (name = "users", description = "User management endpoints"),
        (name = "queue", description = "OCR queue management endpoints"),
        (name = "metrics", description = "System metrics and monitoring endpoints"),
        (name = "notifications", description = "User notification endpoints"),
        (name = "sources", description = "Document source management endpoints"),
        (name = "webdav", description = "WebDAV synchronization endpoints"),
        (name = "ignored_files", description = "Ignored files management endpoints"),
        (name = "ocr", description = "OCR service management endpoints"),
        (name = "health", description = "Health check endpoint"),
    ),
    modifiers(&SecurityAddon),
    info(
        title = "Readur API",
        version = "2.9.0",
        description = "Document management and OCR processing API",
        contact(
            name = "Readur Team",
            email = "support@readur.dev"
        )
    ),
    // Every path already carries its full prefix ("/api/...", "/metrics"),
    // so the server is the site root: a "/api" server made Swagger UI call
    // "/api/api/...".
    servers(
        (url = "/", description = "This Readur server")
    )
)]
pub struct ApiDoc;

struct SecurityAddon;

impl Modify for SecurityAddon {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        if let Some(components) = openapi.components.as_mut() {
            components.add_security_scheme(
                "bearer_auth",
                SecurityScheme::Http(Http::new(HttpAuthScheme::Bearer)),
            )
        }
    }
}

pub fn create_swagger_router() -> Router<Arc<AppState>> {
    SwaggerUi::new("/swagger-ui")
        .url("/api-docs/openapi.json", ApiDoc::openapi())
        .into()
}
