//! What can be learned from the documents themselves, without a language model: which labels the
//! user would give, and which papers are alike. Nothing here reads the database.

pub mod classifier;
pub mod features;
pub mod labels;
pub mod model;
pub mod near;
pub mod similar;
pub mod words;
