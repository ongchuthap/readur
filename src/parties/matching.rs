//! Which record a name in a document belongs to. Linking happens without asking only when a
//! number says so, when the user already decided about the name, or for an organisation known by
//! exactly that name. A person's name alone never suffices: namesakes are common.

use uuid::Uuid;

use super::catalogue::PartyKind;
use super::identifiers::is_tax_code;

/// What is known about one name of one document.
#[derive(Debug, Default)]
pub struct Evidence {
    /// The number printed with the name, digits and letters only.
    pub number: Option<String>,
    /// Records holding that number.
    pub numbered: Vec<Uuid>,
    /// The user's earlier decision: a record, or `Some(None)` to leave the name alone.
    pub rule: Option<Option<Uuid>>,
    /// Records known by this name.
    pub named: Vec<Uuid>,
    /// Records this document is already known to concern, by hand or by a number in its text.
    pub present: Vec<Uuid>,
    /// Personal ID numbers and tax codes of the records above.
    pub official_numbers: Vec<(Uuid, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Link(Uuid, Why),
    /// The user does not want this name asked about.
    Leave,
    /// An organisation with a valid tax code and no record yet.
    Create,
    Ask,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Number,
    Decided,
    Name,
}

impl Why {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Number => "number",
            Self::Decided => "decided",
            Self::Name => "name",
        }
    }
}

pub fn settle(kind: PartyKind, e: &Evidence) -> Verdict {
    if let [party] = e.numbered[..] {
        return Verdict::Link(party, Why::Number);
    }
    match e.rule {
        Some(None) => return Verdict::Leave,
        Some(Some(party)) if !contradicted(party, e) => return Verdict::Link(party, Why::Decided),
        _ => {}
    }
    let mut here = e.named.iter().filter(|p| e.present.contains(p));
    if let (Some(party), None) = (here.next(), here.next()) {
        return Verdict::Link(*party, Why::Name);
    }
    if kind == PartyKind::Organization {
        match e.named[..] {
            [party] if !contradicted(party, e) => return Verdict::Link(party, Why::Name),
            [] if e.rule.is_none() && e.number.as_deref().is_some_and(is_tax_code) => {
                return Verdict::Create
            }
            _ => {}
        }
    }
    Verdict::Ask
}

/// The name is printed with another ID number or tax code than the record's: a namesake.
fn contradicted(party: Uuid, e: &Evidence) -> bool {
    let Some(number) = &e.number else {
        return false;
    };
    let mut official = e
        .official_numbers
        .iter()
        .filter(|(p, n)| *p == party && n.len() == number.len())
        .peekable();
    official.peek().is_some() && official.all(|(_, n)| n != number)
}

#[cfg(test)]
mod tests {
    use super::*;
    use PartyKind::{Organization, Person};

    const A: Uuid = Uuid::from_u128(1);
    const B: Uuid = Uuid::from_u128(2);

    #[test]
    fn a_number_settles_it_whatever_the_name() {
        let e = Evidence {
            numbered: vec![A],
            named: vec![B],
            ..Default::default()
        };
        assert_eq!(settle(Person, &e), Verdict::Link(A, Why::Number));
    }

    #[test]
    fn a_known_name_links_organisations_but_not_people() {
        let e = Evidence {
            named: vec![A],
            ..Default::default()
        };
        assert_eq!(settle(Organization, &e), Verdict::Link(A, Why::Name));
        assert_eq!(settle(Person, &e), Verdict::Ask);
    }

    #[test]
    fn a_decision_holds_until_a_number_contradicts_it() {
        let mut e = Evidence {
            rule: Some(Some(A)),
            named: vec![A, B],
            number: Some("001085000123".into()),
            official_numbers: vec![(A, "0101234567".into())],
            ..Default::default()
        };
        assert_eq!(settle(Person, &e), Verdict::Link(A, Why::Decided));
        e.official_numbers.push((A, "001090000999".into()));
        assert_eq!(settle(Person, &e), Verdict::Ask);
        e.rule = Some(None);
        assert_eq!(settle(Person, &e), Verdict::Leave);
    }

    #[test]
    fn namesakes_are_told_apart_by_who_the_document_already_concerns() {
        let e = Evidence {
            named: vec![A, B],
            present: vec![B],
            ..Default::default()
        };
        assert_eq!(settle(Person, &e), Verdict::Link(B, Why::Name));
        let both = Evidence {
            present: vec![A, B],
            ..e
        };
        assert_eq!(settle(Person, &both), Verdict::Ask);
    }

    #[test]
    fn only_an_unknown_organisation_with_a_valid_tax_code_is_created() {
        let with = |number: &str| Evidence {
            number: Some(number.into()),
            ..Default::default()
        };
        assert_eq!(settle(Organization, &with("0100109106")), Verdict::Create);
        assert_eq!(settle(Organization, &with("0100109107")), Verdict::Ask);
        assert_eq!(settle(Person, &with("0100109106")), Verdict::Ask);
    }
}
