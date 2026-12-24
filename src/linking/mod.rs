//! Finds people, organisations and numbers in the text of a document and works out how they are
//! linked. Nothing here reads the database or calls a model.

pub mod around;
pub mod clusters;
pub mod directory;
pub mod due;
pub mod family;
mod forms;
pub mod graph;
pub mod letterhead;
pub mod mentions;
pub mod numbers;
pub mod orgs;
pub mod overview;
pub mod paths;
pub mod persons;
pub mod reader;
pub mod relations;
pub mod score;
mod signature;
pub mod stats;
pub mod text;

#[cfg(test)]
mod acceptance_tests;
