// Re-export all model types for backward compatibility and ease of use

pub mod api_key;
pub mod arrivals;
pub mod comment;
pub mod document;
pub mod email_source;
pub mod knowledge;
pub mod label;
pub mod label_learning;
pub mod library_check;
pub mod likeness;
pub mod linking;
pub mod ocr;
pub mod parties;
pub mod party_accounts;
pub mod photos;
pub mod queue;
pub mod responses;
pub mod rule;
pub mod saved_filter;
pub mod search;
pub mod settings;
pub mod shared_link;
pub mod source;
pub mod source_error;
pub mod trash;
pub mod user;

// Re-export commonly used types
pub use arrivals::*;
pub use document::*;
pub use email_source::*;
pub use ocr::*;
pub use queue::*;
pub use search::*;
pub use settings::*;
pub use source::*;
pub use source_error::*;
pub use user::*;

pub use responses::*;
