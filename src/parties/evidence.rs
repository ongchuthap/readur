//! What a number, link or address in a document says about whom the document concerns.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;
use uuid::Uuid;

use super::accounts::is_mobile;
use super::catalogue::{self, FieldShape, PartyKind};
use super::identifiers::{self, MIN_IDENTIFIER_CHARS};
use super::links::{self, Link};
use super::privacy::{exposure, mask};
use super::recognise::services_in;
use super::services::{self, IdKind, Service, Strength};
use crate::utils::accents::plain_words;

/// Links, addresses and codes looked at in one document.
const MAX_FOUND: usize = 500;
/// How far before and after an account number its bank is named.
const BEFORE: usize = 60;
const AFTER: usize = 120;

/// Everything in a text that can name an account or a person.
#[derive(Debug, Default)]
pub struct Found {
    /// Numbers, codes and addresses, in the forms they are compared in.
    values: HashSet<String>,
    /// `(service, identifier)` of links to accounts.
    links: HashSet<(&'static str, String)>,
}

impl Found {
    pub fn in_text(text: &str) -> Self {
        static EMAIL: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?i)\b[a-z0-9._%+-]+@[a-z0-9-]+(?:\.[a-z0-9-]+)+\b").expect("valid regex")
        });
        static CODE: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"\b[0-9A-Za-z]{21,90}\b").expect("valid regex"));
        static LINK: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r#"(?i)(?:https?://|\b)(?:[a-z0-9-]+\.)+[a-z]{2,}/[^\s<>"]+"#)
                .expect("valid regex")
        });
        let mut found = Self {
            values: identifiers::numbers_in(text).into_iter().collect(),
            links: HashSet::new(),
        };
        let mailbox = |text: &str| {
            let provider = services::mail_provider(text)?;
            Some(provider.identify(text)?.norm)
        };
        for email in EMAIL.find_iter(text).take(MAX_FOUND) {
            found.values.insert(email.as_str().to_lowercase());
            found.values.extend(mailbox(email.as_str()));
        }
        for code in CODE.find_iter(text).take(MAX_FOUND) {
            found.values.insert(code.as_str().to_string());
            found.values.insert(code.as_str().to_lowercase());
        }
        for link in LINK.find_iter(text).take(MAX_FOUND) {
            let Some(url) = links::first_in(link.as_str()) else {
                continue;
            };
            if let Link::Account(service, identity) = links::read(&url, None) {
                found.links.insert((&service.key, identity.norm));
            }
        }
        found
    }

    /// Adds a number a model read from the document.
    pub fn insert(&mut self, number: String) {
        self.values.insert(number);
    }

    /// Everything a record is looked up by.
    pub fn keys(&self) -> Vec<String> {
        let links = self.links.iter().map(|(_, id)| id.clone());
        self.values.iter().cloned().chain(links).collect()
    }
}

/// A number or account on record that a document mentions.
#[derive(Debug, Clone)]
pub struct Held {
    pub party: Uuid,
    pub kind: PartyKind,
    /// Every name of the record.
    pub names: Vec<String>,
    pub field: String,
    pub service: Option<String>,
    pub value: String,
    pub norm: String,
    /// The number a service gave the account, when it is recorded beside its name.
    pub number: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Says {
    /// The document may concern the record; somebody has to say so.
    Perhaps,
    Surely,
}

impl Held {
    /// Two records that hold the same thing are equal in this. A household business has the number
    /// of its owner, and a document with it concerns both.
    fn same_as(&self) -> (Option<PartyKind>, Option<&str>, &str) {
        let kind = self.is_identity_number().then_some(self.kind);
        (kind, self.service.as_deref(), &self.norm)
    }

    /// What gave the record away, as far as it may be shown.
    pub fn reason(&self) -> String {
        if exposure(self.kind, &self.field, self.service.as_deref()).is_open() {
            self.value.clone()
        } else {
            mask(&self.value)
        }
    }

    pub fn is_identity_number(&self) -> bool {
        catalogue::field(self.kind, &self.field).is_some_and(|f| f.shape == FieldShape::Id)
    }
}

/// What each of `held` says about the document with this `text`; those that say nothing are left
/// out. What two records hold is either's.
pub fn weigh(text: &str, found: &Found, held: Vec<Held>) -> Vec<(Held, Says)> {
    let mut holders: HashMap<_, HashSet<Uuid>> = HashMap::new();
    for h in &held {
        holders.entry(h.same_as()).or_default().insert(h.party);
    }
    let shared: Vec<bool> = held
        .iter()
        .map(|h| holders[&h.same_as()].len() > 1)
        .collect();
    let plain = format!(" {} ", plain_words(text));
    held.into_iter()
        .zip(shared)
        .filter_map(|(h, shared)| {
            let says = if !h.is_identity_number() {
                account_says(text, &plain, found, &h)?
            } else if h.norm.len() >= MIN_IDENTIFIER_CHARS {
                Says::Surely
            } else {
                // A short number can be anything unless a name stands with it.
                Says::Perhaps
            };
            Some((h, if shared { Says::Perhaps } else { says }))
        })
        .collect()
}

fn account_says(text: &str, plain: &str, found: &Found, held: &Held) -> Option<Says> {
    let named = || {
        held.names
            .iter()
            .any(|name| names_somebody(held.kind, name, plain))
    };
    let with_name = |named: bool| if named { Says::Surely } else { Says::Perhaps };
    let Some(service) = held.service.as_deref().and_then(services::service) else {
        // A bank account whose bank nobody recorded.
        let long = held.norm.len() >= MIN_IDENTIFIER_CHARS && found.values.contains(&held.norm);
        return (held.field == "bank_account" && long).then(|| with_name(named()));
    };
    let linked = |id: &str| {
        found
            .links
            .contains(&(service.key.as_str(), id.to_string()))
    };
    let fixed = held.number.as_deref().filter(|n| linked(n));
    let identity = service.identify(&held.value);
    let strength = match (&identity, fixed) {
        (_, Some(_)) => service.strength_id.unwrap_or(service.strength),
        (Some(identity), None) => service.strength_of(identity),
        (None, None) => return None,
    };
    let mut strength = strength;
    if fixed.is_none() && !linked(&held.norm) {
        let long = held.norm.chars().count() >= MIN_IDENTIFIER_CHARS;
        if !long || !found.values.contains(&held.norm) {
            return None;
        }
        strength = without_link(text, service, identity.as_ref()?.kind, &held.norm, strength)?;
    }
    match strength {
        Strength::Strong => Some(Says::Surely),
        Strength::Medium => Some(with_name(named())),
        Strength::Weak | Strength::Household => Some(Says::Perhaps),
        Strength::None => None,
    }
}

/// How sure an identifier makes its holder when the text has it without a link to the service;
/// `None` when it is one of another service.
fn without_link(
    text: &str,
    service: &Service,
    kind: IdKind,
    norm: &str,
    strength: Strength,
) -> Option<Strength> {
    match kind {
        // Somebody's own, whatever they use it for.
        IdKind::Phone
        | IdKind::Email
        | IdKind::WalletAddress
        | IdKind::NationalId
        | IdKind::EidNumber
        | IdKind::TaxCode
        | IdKind::SocialInsurance
        | IdKind::PlateNumber => Some(strength),
        _ => match service_beside(text, norm, service) {
            Beside::Own if service.strength == Strength::Strong => Some(Strength::Strong),
            Beside::Own => Some(strength),
            Beside::Other => None,
            // Every service numbers its customers from one; only bank accounts are long enough.
            Beside::Unclear if kind == IdKind::AccountNumber => Some(strength),
            Beside::Unclear if strength == Strength::None => Some(strength),
            Beside::Unclear => Some(Strength::Weak),
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Beside {
    Own,
    Other,
    Unclear,
}

/// Which service of the same kind as `service` the text names beside `number`.
fn service_beside(text: &str, number: &str, service: &Service) -> Beside {
    let Some(pattern) = spaced(number) else {
        return Beside::Unclear;
    };
    let mut told = HashSet::new();
    for place in pattern.find_iter(text) {
        let before = &text[..place.start()];
        let from = before
            .char_indices()
            .rev()
            .nth(BEFORE - 1)
            .map_or(0, |(at, _)| at);
        let after = &text[place.end()..];
        let to = after
            .char_indices()
            .nth(AFTER)
            .map_or(after.len(), |(at, _)| at);
        let before = until_a_number(before[from..].char_indices().rev(), &before[from..], true);
        let after = until_a_number(after[..to].char_indices(), &after[..to], false);
        let same_kind = |s: &Service| s.category().field == service.category().field;
        let nearest = |mut names: Vec<&'static Service>| {
            names.retain(|s| same_kind(s));
            names.first().map(|s| s.key == service.key)
        };
        let names = |part: &str| services_in(part).into_iter().map(|n| n.service);
        told.extend(nearest(names(after).collect()));
        told.extend(nearest(names(before).rev().collect()));
    }
    match (told.contains(&true), told.contains(&false)) {
        (true, false) => Beside::Own,
        (false, true) => Beside::Other,
        _ => Beside::Unclear,
    }
}

/// The part of `text` before the next number long enough to be another account, going the way
/// `chars` does.
fn until_a_number(chars: impl Iterator<Item = (usize, char)>, text: &str, backwards: bool) -> &str {
    const ANOTHER: usize = 6;
    let mut digits = 0;
    for (at, c) in chars {
        digits = match c {
            '0'..='9' => digits + 1,
            ' ' | '.' | '-' => digits,
            _ => 0,
        };
        if digits == ANOTHER {
            return if backwards { &text[at..] } else { &text[..at] };
        }
    }
    text
}

/// Finds `number` however it is spaced; `None` when it is not made of letters and digits.
fn spaced(number: &str) -> Option<Regex> {
    if !number.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    let chars: Vec<String> = number.chars().map(String::from).collect();
    let pattern = format!(r"(?i)\b{}\b", chars.join(r"[ .\-]?"));
    Regex::new(&pattern).ok()
}

/// Whether the text, in plain words, has a name that is one person's: a given name alone is
/// anybody's.
fn names_somebody(kind: PartyKind, name: &str, plain: &str) -> bool {
    let name = plain_words(name);
    let telling = kind == PartyKind::Organization && name.len() >= 4 || name.contains(' ');
    telling && plain.contains(&format!(" {name} "))
}

/// A pattern for Postgres that finds `number` in a text with spaces, dots or dashes in it.
pub fn printed_pattern(number: &str) -> Option<String> {
    let escaped = |c: char| match c {
        c if c.is_alphanumeric() => c.to_string(),
        c => format!("\\{c}"),
    };
    let usable = |c: char| c.is_alphanumeric() || c.is_ascii_punctuation();
    if !number.chars().all(usable) {
        return None;
    }
    let mut chars: Vec<String> = number.chars().map(escaped).collect();
    if is_mobile(number) {
        chars[0] = r"(0|\+?84)".into();
    }
    Some(format!(
        "(^|[^0-9A-Za-z]){}($|[^0-9A-Za-z])",
        chars.join("[ .-]?")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const AN: Uuid = Uuid::from_u128(1);
    const BINH: Uuid = Uuid::from_u128(2);

    fn held(party: Uuid, name: &str, service: Option<&str>, value: &str) -> Held {
        let known = service.and_then(services::service);
        let field = known.map_or("bank_account", |s| s.category().field.as_str());
        Held {
            party,
            kind: PartyKind::Person,
            names: vec![name.into()],
            field: field.into(),
            service: service.map(Into::into),
            value: value.into(),
            norm: known.map_or(value.into(), |s| s.identify(value).unwrap().norm),
            number: None,
        }
    }

    fn says(text: &str, held: Held) -> Option<Says> {
        let found = Found::in_text(text);
        let mentioned = found.keys().contains(&held.norm)
            || held
                .number
                .as_ref()
                .is_some_and(|n| found.keys().contains(n));
        let weighed = weigh(text, &found, vec![held]);
        weighed.first().map(|(_, says)| *says).filter(|_| mentioned)
    }

    #[test]
    fn a_bank_account_links_on_its_own() {
        let account = || held(AN, "Nguyễn Văn An", Some("vietcombank"), "0011000012345");
        for text in [
            "Chuyển vào 0011 0000 12345",
            "Số tài khoản: 0011.0000.12345 tại Ngân hàng TMCP Ngoại thương Việt Nam",
            "Vietcombank: 0011000012345; MB Bank: 1900001234567",
        ] {
            assert_eq!(says(text, account()), Some(Says::Surely), "{text}");
        }
        assert_eq!(says("Chuyển vào 0011000012346", account()), None);
    }

    #[test]
    fn the_same_digits_at_another_bank_are_another_account() {
        let account = || held(AN, "Nguyễn Văn An", Some("vpbank"), "0011000012345");
        for text in [
            "STK 0011000012345 tại Vietcombank",
            "Ngân hàng MB, số tài khoản 0011000012345",
        ] {
            assert_eq!(says(text, account()), None, "{text}");
        }
    }

    #[test]
    fn an_account_number_that_is_a_phone_number_needs_its_bank_or_a_name() {
        let account = || held(AN, "Nguyễn Văn An", Some("mb_bank"), "0900000001");
        let of = |text| says(text, account());
        assert_eq!(of("Liên hệ: 0900 000 001"), Some(Says::Perhaps));
        assert_eq!(
            of("Liên hệ ông Nguyễn Văn An: 0900 000 001"),
            Some(Says::Surely)
        );
        assert_eq!(of("TK số 0900000001 MB Bank"), Some(Says::Surely));
        assert_eq!(of("TK số 0900000001 VPBank"), None);
        let unnamed = held(AN, "Nguyễn Văn An", None, "0900000001");
        assert_eq!(says("Gọi 0900000001", unnamed), Some(Says::Perhaps));
    }

    #[test]
    fn a_phone_or_user_name_needs_the_holders_name() {
        let zalo = || held(AN, "Nguyễn Văn An", Some("zalo"), "0900000001");
        assert_eq!(says("ĐT/Zalo: 0900.000.001", zalo()), Some(Says::Perhaps));
        assert_eq!(
            says("NGUYEN VAN AN, ĐT/Zalo: +84 900 000 001", zalo()),
            Some(Says::Surely)
        );
        // "An" alone is anybody.
        let short = held(AN, "An", Some("zalo"), "0900000001");
        assert_eq!(says("Anh An, 0900000001", short), Some(Says::Perhaps));

        let facebook = || held(AN, "Nguyễn Văn An", Some("facebook"), "an.nguyen.1985");
        assert_eq!(
            says("Xem https://www.facebook.com/an.nguyen.1985", facebook()),
            Some(Says::Perhaps)
        );
        // Another service's user of the same name.
        assert_eq!(
            says("https://www.instagram.com/annguyen1985", facebook()),
            None
        );
    }

    #[test]
    fn a_number_the_service_gave_links_on_its_own() {
        let mut account = held(AN, "Nguyễn Văn An", Some("facebook"), "an.nguyen.1985");
        account.number = Some("100000000000001".into());
        let link = "https://www.facebook.com/profile.php?id=100000000000001";
        assert_eq!(says(link, account.clone()), Some(Says::Surely));
        assert_eq!(says("mã 100000000000001", account), None);
    }

    #[test]
    fn what_names_a_home_or_a_card_only_suggests() {
        let power = held(AN, "Nguyễn Văn An", Some("evn_hanoi"), "PD10AA0431952");
        assert_eq!(
            says("Nguyễn Văn An, Mã KH PD10AA0431952", power),
            Some(Says::Perhaps)
        );
        let netflix = held(AN, "Nguyễn Văn An", Some("netflix"), "an@example.com");
        assert_eq!(says("Nguyễn Văn An, an@example.com", netflix), None);
    }

    #[test]
    fn what_two_records_hold_is_not_decided() {
        let text = "Nguyễn Văn An, STK 0011000012345 Vietcombank";
        let found = Found::in_text(text);
        let both = vec![
            held(AN, "Nguyễn Văn An", Some("vietcombank"), "0011000012345"),
            held(BINH, "Trần Thị Bình", Some("vietcombank"), "0011000012345"),
        ];
        let weighed = weigh(text, &found, both);
        assert_eq!(weighed.len(), 2);
        assert!(weighed.iter().all(|(_, says)| *says == Says::Perhaps));
    }

    #[test]
    fn the_reason_does_not_give_a_hidden_number_away() {
        let bank = held(AN, "Nguyễn Văn An", Some("vietcombank"), "0011000012345");
        assert_eq!(bank.reason(), "••••345");
        let zalo = held(AN, "Nguyễn Văn An", Some("zalo"), "0900000001");
        assert_eq!(zalo.reason(), "0900000001");
    }
}
