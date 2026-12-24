//! MCP tools, one module per area. Each module contributes a named
//! `#[tool_router]` that `ReadurMcp::new` combines.

pub mod accounts;
pub mod documents;
pub mod groups;
pub mod knowledge;
pub mod label_learning;
pub mod labels;
pub mod library;
pub mod likeness;
pub mod linking;
pub mod parties;
pub mod photos;
pub mod resources;
pub mod rules;
pub mod saved_filters;
pub mod search;
pub mod sources;
pub mod status;
pub mod trash;
