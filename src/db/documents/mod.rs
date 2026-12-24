// Documents database operations organized into focused modules

mod crud;
mod glance;
pub(in crate::db) mod helpers;
mod management;
mod operations;
mod paper_filters;
mod search;
mod search_query;
mod snippets;
mod trigram;

// Re-export helper functions for use by other modules if needed
pub use helpers::*;
pub use search_query::boolean_to_tsquery;
pub mod sync_identity;
