//! Names read from documents and what links them. Every query is scoped to the owner.
//!
//! A name without a record has a tentative one, which only `document_entities` points to: links,
//! facts and faces make a record of it, so the queries of other modules never meet one.

mod decisions;
mod evidence;
mod network;
mod reading;
mod settling;

pub(super) use decisions::{drop_repeated, join_tentative};
pub use evidence::{FoundName, NamingDocument, StatedFact, WrittenText};
pub(super) use network::relation_fields;
pub(super) use reading::{relink, replace_source, Seen};
pub use reading::{Batch, Known, MAX_ATTEMPTS, READER_VERSION};
pub(super) use settling::{contacts_held, contradicted, keep_records, likely_records, Kept, Paper};
