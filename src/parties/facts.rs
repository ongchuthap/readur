//! One statement about a party: how it is checked before it is stored.

use uuid::Uuid;

use super::catalogue::{self, FieldShape, PartyKind};
use super::identifiers;
use crate::models::parties::FactInput;
use crate::utils::bounds::check_text;

const MAX_VALUE_CHARS: usize = 10_000;
/// Longest value of a name, number, date or address.
const MAX_SHORT_CHARS: usize = 500;

/// A fact, checked and ready to store.
#[derive(Debug, Clone, Default)]
pub struct NewFact {
    pub field: String,
    pub label: Option<String>,
    pub value: String,
    /// What the value is compared by; `None` for its unaccented lower case.
    pub norm: Option<String>,
    pub related_party_id: Option<Uuid>,
    pub start: Option<String>,
    pub end: Option<String>,
    pub place: Option<String>,
    pub number: Option<String>,
    pub issuer: Option<String>,
    pub note: Option<String>,
    pub document_id: Option<Uuid>,
    pub quote: Option<String>,
    pub origin: Origin,
    pub proposed: bool,
}

/// Who recorded a fact.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Origin {
    #[default]
    User,
    Ai,
    Import,
}

impl Origin {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Ai => "ai",
            Self::Import => "import",
        }
    }
}

/// Something a document says about one of the names in it.
#[derive(Debug, Clone)]
pub struct Proposal {
    pub kind: PartyKind,
    pub name: String,
    pub fact: NewFact,
}

impl NewFact {
    pub fn text(field: &str, value: &str) -> Self {
        Self {
            field: field.into(),
            value: value.into(),
            ..Self::default()
        }
    }

    /// Checks `input` against the catalogue; the error says what is wrong with it.
    pub fn read(kind: PartyKind, input: FactInput) -> Result<Self, String> {
        let field = catalogue::field(kind, &input.field).ok_or_else(|| {
            format!(
                "\"{}\" is not a field of a {}; see the catalogue, or use {} with a label",
                input.field,
                kind.as_str(),
                catalogue::CUSTOM
            )
        })?;
        let line = |name: &str, value: Option<String>, max: usize| {
            let value = value
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty());
            match &value {
                Some(v) if !check_text(v, max) => {
                    Err(format!("{name} is longer than {max} characters"))
                }
                _ => Ok(value),
            }
        };
        let long = matches!(field.shape, FieldShape::Text | FieldShape::Event);
        let max_value = if long && !field.key.starts_with("name.") {
            MAX_VALUE_CHARS
        } else {
            MAX_SHORT_CHARS
        };
        let mut value = line("value", input.value, max_value)?;
        let mut start = line("start", input.start, MAX_SHORT_CHARS)?;
        if field.shape == FieldShape::Date && start.is_none() {
            start = value.take();
        }
        let fact = Self {
            label: line("label", input.label, MAX_SHORT_CHARS)?
                .filter(|_| field.key == catalogue::CUSTOM),
            norm: value
                .as_deref()
                .and_then(|v| identifiers::normalize(field, v)),
            value: value.unwrap_or_default(),
            related_party_id: input
                .related_party_id
                .filter(|_| field.shape == FieldShape::Relation),
            start,
            end: line("end", input.end, MAX_SHORT_CHARS)?,
            place: line("place", input.place, MAX_SHORT_CHARS)?,
            number: line("number", input.number, MAX_SHORT_CHARS)?,
            issuer: line("issuer", input.issuer, MAX_SHORT_CHARS)?,
            note: line("note", input.note, MAX_VALUE_CHARS)?,
            document_id: input.document_id,
            field: input.field,
            ..Self::default()
        };
        if fact.field == catalogue::CUSTOM && fact.label.is_none() {
            return Err("A custom field needs a label".into());
        }
        let says_something = !fact.value.is_empty()
            || fact.related_party_id.is_some()
            || fact.document_id.is_some()
            || [
                &fact.start,
                &fact.end,
                &fact.place,
                &fact.number,
                &fact.note,
            ]
            .iter()
            .any(|v| v.is_some());
        if !says_something {
            return Err(format!("{} has no value", fact.field));
        }
        Ok(fact)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(field: &str, value: &str) -> Result<NewFact, String> {
        NewFact::read(
            PartyKind::Person,
            FactInput {
                field: field.into(),
                value: Some(value.into()),
                ..Default::default()
            },
        )
    }

    #[test]
    fn a_date_given_as_the_value_is_the_date() {
        let fact = read("birth.date", " 12/3/1948 ").unwrap();
        assert_eq!(fact.start.as_deref(), Some("12/3/1948"));
        assert_eq!(fact.value, "");
    }

    #[test]
    fn unknown_empty_and_oversized_facts_are_refused() {
        assert!(read("shoe_size", "42").unwrap_err().contains("not a field"));
        assert!(read("occupation", "  ").is_err());
        assert!(read("phone", &"1".repeat(501)).is_err());
        assert!(read("note", &"a".repeat(501)).is_ok());
        assert!(read("occupation", "a\0b").is_err());
    }

    #[test]
    fn a_custom_field_is_named_by_its_label() {
        assert!(read(catalogue::CUSTOM, "42").is_err());
        let fact = NewFact::read(
            PartyKind::Person,
            FactInput {
                field: catalogue::CUSTOM.into(),
                label: Some("Cỡ giày".into()),
                value: Some("42".into()),
                ..Default::default()
            },
        );
        assert_eq!(fact.unwrap().label.as_deref(), Some("Cỡ giày"));
    }
}
