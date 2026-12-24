//! What is hidden about people until it is asked for.

use super::catalogue::{self, PartyKind};
use super::identifiers::MIN_IDENTIFIER_CHARS;
use super::services;

/// How much of a fact is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exposure {
    Open,
    /// Only the end of its value, and nothing that gives the rest away.
    Masked,
    /// Not even which service the account is with: that alone tells too much.
    Discreet,
}

impl Exposure {
    pub fn is_open(self) -> bool {
        self == Self::Open
    }
}

/// How much is shown of a fact of a `kind` in `field`, about an account with `service` when it is
/// one. The service decides, then its category, then the field; what an organisation has with a
/// service is only as secret as its field.
pub fn exposure(kind: PartyKind, field: &str, service: Option<&str>) -> Exposure {
    let service = service
        .and_then(services::service)
        .filter(|_| kind == PartyKind::Person);
    let category = service.map(|s| s.category());
    let secret = service
        .and_then(|s| s.secret)
        .or(category.filter(|c| c.secret).map(|_| true))
        .unwrap_or_else(|| catalogue::field(kind, field).is_some_and(|f| f.secret));
    match secret {
        true if category.is_some_and(|c| c.discreet) => Exposure::Discreet,
        true => Exposure::Masked,
        false => Exposure::Open,
    }
}

/// The last three characters of a long value, so that two of them can be told apart.
pub fn mask(value: &str) -> String {
    let count = value.chars().count();
    match count {
        0 => String::new(),
        1..8 => "••••".into(),
        _ => format!("••••{}", value.chars().skip(count - 3).collect::<String>()),
    }
}

/// `text` with its end only, if it is a number that identifies a person: every long number of a
/// person, and the 12 digits a household business has from its owner.
pub fn number_shown(kind: PartyKind, text: String, reveal: bool) -> String {
    const PERSONAL_ID_DIGITS: usize = 12;
    let digits = text.chars().filter(char::is_ascii_digit).count();
    let personal = match kind {
        PartyKind::Person => digits >= MIN_IDENTIFIER_CHARS,
        PartyKind::Organization => digits == PERSONAL_ID_DIGITS,
    };
    if personal && !reveal {
        mask(&text)
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_masked_value_keeps_only_its_end() {
        assert_eq!(mask("001048000123"), "••••123");
        assert_eq!(mask("Nhóm A"), "••••");
        assert_eq!(mask(""), "");
    }

    #[test]
    fn the_service_decides_before_the_field() {
        let person = |field, service| exposure(PartyKind::Person, field, service);
        assert_eq!(person("phone", None), Exposure::Open);
        assert_eq!(person("id.national", None), Exposure::Masked);
        assert_eq!(person("messaging", Some("zalo")), Exposure::Open);
        assert_eq!(person("account", Some("netflix")), Exposure::Open);
        assert_eq!(person("account", Some("vneid")), Exposure::Masked);
        assert_eq!(person("account", Some("tinder")), Exposure::Discreet);
        assert_eq!(person("account", Some("strava")), Exposure::Discreet);
        // Recorded in an open field before its service was known.
        assert_eq!(person("messaging", Some("vietcombank")), Exposure::Masked);
        assert_eq!(person("bank_account", None), Exposure::Masked);
        let organization = |field, service| exposure(PartyKind::Organization, field, service);
        assert_eq!(
            organization("bank_account", Some("vietcombank")),
            Exposure::Open
        );
    }
}
