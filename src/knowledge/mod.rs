//! Document analysis: once a document's text is extracted, the active AI provider reads it and
//! proposes a name, metadata, tags and entities; entities shared with other documents become
//! links between them.
//!
//! - [`provider`] sends one prompt to a model and gets one JSON object back;
//! - [`analysis`] builds the prompt and turns the answer into validated metadata;
//! - [`extraction`] asks what the document says about the people and organisations in it;
//! - `lenient` reads those answers field by field, so one slip costs one field;
//! - [`privacy`] keeps identity, health and bank papers on the local network;
//! - [`worker`] drains the queue (`ai_jobs`).

pub mod analysis;
pub mod extraction;
mod lenient;
pub mod name_template;
pub mod naming;
pub mod privacy;
pub mod provider;
pub mod worker;
