//! Finds people, organisations and numbers in the text of a document and works out how they are
//! linked. Nothing here reads the database or calls a model.

pub mod clusters;
pub mod directory;
pub mod family;
pub mod graph;
pub mod numbers;
pub mod orgs;
pub mod paths;
pub mod persons;
pub mod reader;
pub mod relations;
pub mod score;
pub mod stats;
pub mod text;

#[cfg(test)]
mod acceptance_tests;
