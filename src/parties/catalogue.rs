//! Everything that can be recorded about a person or an organisation. Adding a field is adding a
//! line to `catalogue.json`.

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use ts_rs::TS;
use utoipa::ToSchema;

/// The field whose meaning is given by the fact's own label.
pub const CUSTOM: &str = "record.custom";

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Serialize,
    Deserialize,
    ToSchema,
    TS,
    schemars::JsonSchema,
)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum PartyKind {
    Person,
    Organization,
}

impl PartyKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::Organization => "organization",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Self::Person, Self::Organization]
            .into_iter()
            .find(|k| k.as_str() == value)
    }
}

/// Which parts of a fact a field uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum FieldShape {
    /// A value.
    Text,
    /// A day, which may be partly known.
    Date,
    /// A phone number, address or link, and when it was in use.
    Contact,
    /// A number with its issuer, issue date and expiry.
    Id,
    /// An account with a service: its name or number there, and what goes with it.
    Account,
    /// Another person or organisation, and in what capacity.
    Relation,
    /// Something that happened: when, where, under which decision.
    Event,
    /// A document.
    Document,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct FieldLabel {
    pub vi: String,
    pub en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct DocumentRole {
    pub key: String,
    pub vi: String,
    pub en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct FieldGroup {
    pub key: String,
    pub kind: PartyKind,
    pub vi: String,
    pub en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct Field {
    pub key: String,
    pub kind: PartyKind,
    pub group: String,
    pub shape: FieldShape,
    pub vi: String,
    pub en: String,
    /// What to write in it, in Vietnamese.
    #[serde(default)]
    pub hint: Option<String>,
    /// A record can hold several.
    #[serde(default)]
    pub many: bool,
    /// Offered on every record, filled in or not.
    #[serde(default)]
    pub core: bool,
    /// Hidden until asked for.
    #[serde(default)]
    pub secret: bool,
    /// Looked for by analysis.
    #[serde(default)]
    pub ai: bool,
    /// For a relation, what this party is to the other one.
    #[serde(default)]
    pub inverse: Option<FieldLabel>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct PartyCatalogue {
    /// What a party can be to a document.
    pub roles: Vec<DocumentRole>,
    pub groups: Vec<FieldGroup>,
    pub fields: Vec<Field>,
}

static CATALOGUE: LazyLock<PartyCatalogue> = LazyLock::new(|| {
    serde_json::from_str(include_str!("catalogue.json")).expect("catalogue.json is valid")
});

pub fn catalogue() -> &'static PartyCatalogue {
    &CATALOGUE
}

pub fn field(kind: PartyKind, key: &str) -> Option<&'static Field> {
    CATALOGUE
        .fields
        .iter()
        .find(|f| f.kind == kind && f.key == key)
}

pub fn is_role(key: &str) -> bool {
    CATALOGUE.roles.iter().any(|r| r.key == key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_field_is_unique_and_belongs_to_a_group_of_its_kind() {
        let c = catalogue();
        let groups: HashSet<_> = c.groups.iter().map(|g| (g.kind, g.key.as_str())).collect();
        let mut seen = HashSet::new();
        for f in &c.fields {
            assert!(groups.contains(&(f.kind, f.group.as_str())), "{}", f.key);
            assert!(seen.insert((f.kind, f.key.as_str())), "{} twice", f.key);
            assert!(f.key.len() <= 60);
        }
        for kind in [PartyKind::Person, PartyKind::Organization] {
            assert!(field(kind, CUSTOM).is_some());
        }
    }

    #[test]
    fn relations_can_be_read_from_the_other_end() {
        for f in &catalogue().fields {
            assert_eq!(
                f.inverse.is_some(),
                f.shape == FieldShape::Relation,
                "{}",
                f.key
            );
        }
    }
}
