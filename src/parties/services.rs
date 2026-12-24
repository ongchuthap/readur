//! The services people and organisations hold accounts with. The list is data (`services.json`);
//! this is its shape and how one is looked up.

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use utoipa::ToSchema;

use super::catalogue::PartyKind;
use crate::utils::accents::plain_words;

/// What tells one account of a service from another.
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
pub enum IdKind {
    Handle,
    Phone,
    Email,
    /// A number or code the service gave the account, which never changes.
    UserId,
    AccountNumber,
    CustomerCode,
    ContractNumber,
    MemberNumber,
    NationalId,
    EidNumber,
    TaxCode,
    SocialInsurance,
    UnitCode,
    StudentCode,
    PatientCode,
    PlateNumber,
    WalletAddress,
    CardLast4,
    Url,
    /// Only a name for it: where a key is kept, whose certificate it is.
    Label,
}

/// How sure an account that a document mentions makes its holder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Strength {
    /// Enough on its own.
    Strong,
    /// Enough when the holder's name is there too.
    Medium,
    Weak,
    /// Names a home or a contract, not one person.
    Household,
    /// Says nothing.
    None,
}

/// The form an identifier is compared in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Normal {
    Phone,
    Email,
    /// Dots and what follows a plus do not count.
    Gmail,
    Handle,
    /// A handle whose dots do not count.
    Facebook,
    Digits,
    Alnum,
    Exact,
}

/// A regular expression written in the data.
#[derive(Debug, Clone, Deserialize)]
#[serde(try_from = "String")]
pub(super) struct Pattern(pub Regex);

impl TryFrom<String> for Pattern {
    type Error = regex::Error;

    fn try_from(pattern: String) -> Result<Self, Self::Error> {
        Regex::new(&pattern).map(Self)
    }
}

/// How links to accounts of a service look. Patterns capture `handle`, `id` or `phone`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Links {
    /// Domains; their subdomains count.
    pub hosts: Vec<String>,
    /// Tried on the path, or on path and query when the pattern has a question mark in it.
    pub paths: Vec<Pattern>,
    /// First parts of a path that are pages of the service, not handles.
    pub reserved: Vec<String>,
    /// Starts of short links, which say whose they are only to someone who opens them.
    pub opaque: Vec<String>,
    pub host_pattern: Option<Pattern>,
    pub url_pattern: Option<Pattern>,
}

/// A service.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
#[serde(deny_unknown_fields)]
pub struct Service {
    pub key: String,
    pub name: String,
    pub category: String,
    #[serde(default = "both_kinds")]
    pub kinds: Vec<PartyKind>,
    /// Offered before anything is typed.
    #[serde(default)]
    pub common: bool,
    /// Stands for many ("another hospital"): the issuer says which.
    #[serde(default)]
    pub generic: bool,
    /// It no longer runs; kept for old records.
    #[serde(default)]
    pub closed: bool,
    /// Its name is a common word too.
    #[serde(default, skip_serializing)]
    #[ts(skip)]
    pub(super) ambiguous: bool,
    /// Hidden until asked for, or not, whatever its category says.
    #[serde(default, skip_serializing)]
    #[ts(skip)]
    pub(super) secret: Option<bool>,
    /// Name of its Simple Icons icon.
    pub icon: Option<String>,
    pub color: Option<String>,
    /// What an account is known by, and what else it can be.
    pub id: IdKind,
    #[serde(default)]
    pub also: Vec<IdKind>,
    pub hint: String,
    #[serde(default, skip_serializing)]
    #[ts(skip)]
    #[schema(ignore)]
    pub(super) format: Option<Pattern>,
    /// Address of an account, with {handle}, {id}, {phone} or {phone84} in it.
    #[serde(default, skip_serializing)]
    #[ts(skip)]
    pub(super) url: Option<String>,
    /// The same for an account known by its number.
    #[serde(default, skip_serializing)]
    #[ts(skip)]
    pub(super) url_id: Option<String>,
    #[serde(default, skip_serializing)]
    #[ts(skip)]
    #[schema(ignore)]
    pub(super) links: Links,
    #[serde(skip_serializing)]
    #[ts(skip)]
    #[schema(ignore)]
    pub(super) normalize: Normal,
    #[serde(skip_serializing)]
    #[ts(skip)]
    #[schema(ignore)]
    pub(super) strength: Strength,
    /// The same for an account known by its number.
    #[serde(default, skip_serializing)]
    #[ts(skip)]
    #[schema(ignore)]
    pub(super) strength_id: Option<Strength>,
    /// Other names, to search by.
    #[serde(default)]
    pub aliases: Vec<String>,
    /// What stands for the bank in a VietQR code.
    #[serde(default, skip_serializing)]
    #[ts(skip)]
    pub(super) bin: Option<String>,
    #[serde(default, skip_serializing)]
    #[ts(skip)]
    pub(super) email_domains: Vec<String>,
    /// What address books call it, besides its names.
    #[serde(default, skip_serializing)]
    #[ts(skip)]
    pub(super) vcard_types: Vec<String>,
}

fn both_kinds() -> Vec<PartyKind> {
    vec![PartyKind::Person, PartyKind::Organization]
}

/// A group of services.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
#[serde(deny_unknown_fields)]
pub struct ServiceCategory {
    pub key: String,
    pub vi: String,
    pub en: String,
    pub icon: String,
    /// The catalogue field that holds accounts with these services.
    pub field: String,
    /// Accounts of people are hidden until asked for.
    #[serde(default)]
    pub secret: bool,
    /// A hidden account does not even say which service it is with.
    #[serde(default, skip_serializing)]
    #[ts(skip)]
    pub(super) discreet: bool,
}

/// What a kind of identifier is called.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
#[serde(deny_unknown_fields)]
pub struct IdKindLabel {
    pub key: IdKind,
    pub vi: String,
    pub en: String,
}

/// Every service, their groups, and what their identifiers are called.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
#[serde(deny_unknown_fields)]
pub struct AccountServices {
    pub id_kinds: Vec<IdKindLabel>,
    pub categories: Vec<ServiceCategory>,
    pub services: Vec<Service>,
}

static SERVICES: LazyLock<AccountServices> = LazyLock::new(|| {
    serde_json::from_str(include_str!("services.json")).expect("services.json is valid")
});

static BY_KEY: LazyLock<HashMap<&str, &Service>> =
    LazyLock::new(|| all().map(|s| (s.key.as_str(), s)).collect());
/// Services by every name they go by, in plain words. The first of a name wins.
pub(super) static BY_NAME: LazyLock<HashMap<String, &Service>> = LazyLock::new(|| {
    let mut names = HashMap::new();
    for service in all() {
        for name in service.names() {
            names.entry(plain_words(name)).or_insert(service);
        }
    }
    // "Matrix (Element)" goes by "Matrix" too, unless another service is just that.
    for service in all() {
        if let Some((name, _)) = service.name.split_once(" (") {
            names.entry(plain_words(name)).or_insert(service);
        }
    }
    // "K+" is a word of its own only by its sign.
    names.retain(|name, _| name.chars().count() > 1);
    names
});

pub fn account_services() -> &'static AccountServices {
    &SERVICES
}

pub(super) fn all() -> impl Iterator<Item = &'static Service> {
    SERVICES.services.iter()
}

pub fn service(key: &str) -> Option<&'static Service> {
    BY_KEY.get(key).copied()
}

/// Keys of the services whose accounts are one holder's own.
pub fn telling_keys() -> Vec<&'static str> {
    all()
        .filter(|s| matches!(s.strength, Strength::Strong | Strength::Medium))
        .map(|s| s.key.as_str())
        .collect()
}

/// The service that goes by `name`: its key, a name, or what an address book calls it.
pub fn named(name: &str) -> Option<&'static Service> {
    let plain = plain_words(name);
    service(name.trim())
        .or_else(|| BY_NAME.get(&plain).copied())
        .or_else(|| all().find(|s| s.vcard_types.contains(&plain)))
}

/// The bank or wallet with this number in the VietQR system.
pub(super) fn with_bin(bin: &str) -> Option<&'static Service> {
    all().find(|s| s.bin.as_deref() == Some(bin))
}

/// Who runs the mailbox `email`.
pub(super) fn mail_provider(email: &str) -> Option<&'static Service> {
    let domain = email.rsplit_once('@')?.1.to_lowercase();
    all().find(|s| s.email_domains.contains(&domain))
}

impl Service {
    pub fn category(&self) -> &'static ServiceCategory {
        SERVICES
            .categories
            .iter()
            .find(|c| c.key == self.category)
            .expect("every service has a category")
    }

    /// Its name and its other names.
    pub(super) fn names(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.name.as_str()).chain(self.aliases.iter().map(String::as_str))
    }

    /// Whether one of its names has all the words of `query`, for a search.
    pub fn matches(&self, query: &str) -> bool {
        let words = plain_words(query);
        self.key == query
            || self
                .names()
                .map(plain_words)
                .any(|name| words.split(' ').all(|w| name.contains(w)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parties::catalogue::{field, FieldShape};
    use std::collections::HashSet;

    /// Loading compiles every pattern.
    #[test]
    fn every_service_is_unique_and_complete() {
        let mut keys = HashSet::new();
        for s in all() {
            assert!(keys.insert(&s.key), "{} twice", s.key);
            assert!(s.key.len() <= 40, "{}", s.key);
            assert!(!s.name.is_empty() && !s.hint.is_empty(), "{}", s.key);
            assert!(!s.kinds.is_empty(), "{}", s.key);
            assert_eq!(service(&s.key).map(|s| &s.key), Some(&s.key));
            assert!(
                SERVICES.categories.iter().any(|c| c.key == s.category),
                "{}",
                s.key
            );
            for kind in s.also.iter().chain([&s.id]) {
                assert!(
                    SERVICES.id_kinds.iter().any(|k| k.key == *kind),
                    "{}",
                    s.key
                );
            }
        }
        assert!(keys.len() > 400);
    }

    #[test]
    fn every_category_has_a_field_that_holds_accounts() {
        for c in &SERVICES.categories {
            for kind in both_kinds() {
                let shape = field(kind, &c.field).map(|f| f.shape);
                assert_eq!(shape, Some(FieldShape::Account), "{} {:?}", c.key, kind);
            }
            assert!(!c.discreet || c.secret, "{}", c.key);
        }
    }

    #[test]
    fn link_patterns_say_whose_the_account_is() {
        for s in all() {
            let l = &s.links;
            let patterns = l.paths.iter().chain(&l.host_pattern).chain(&l.url_pattern);
            for Pattern(p) in patterns {
                let told = p
                    .capture_names()
                    .flatten()
                    .any(|n| matches!(n, "handle" | "id" | "phone"));
                assert!(told, "{}: {p}", s.key);
            }
            assert_eq!(l.hosts.is_empty(), l.paths.is_empty(), "{}", s.key);
        }
    }

    #[test]
    fn banks_are_told_apart_by_their_numbers() {
        let mut seen = HashSet::new();
        for bin in all().filter_map(|s| s.bin.as_deref()) {
            assert!(
                bin.len() == 6 && bin.bytes().all(|b| b.is_ascii_digit()),
                "{bin}"
            );
            assert!(seen.insert(bin), "{bin} twice");
        }
        assert!(seen.len() > 40);
        assert_eq!(with_bin("970436").map(|s| &*s.key), Some("vietcombank"));
    }

    #[test]
    fn services_are_found_by_any_of_their_names() {
        for (name, key) in [
            ("zalo", "zalo"),
            ("VCB", "vietcombank"),
            ("Ngân hàng TMCP Ngoại thương Việt Nam", "vietcombank"),
            ("Đông Á", "vikki_bank"),
            ("OceanBank", "mbv"),
            ("sinaweibo", "weibo"),
        ] {
            assert_eq!(named(name).map(|s| &*s.key), Some(key), "{name}");
        }
        assert!(named("").is_none() && named("Tiệm tạp hoá").is_none());
        assert_eq!(
            mail_provider("an@GMAIL.com").map(|s| &*s.key),
            Some("google")
        );
        assert!(service("vietcombank").unwrap().matches("ngoai thuong"));
        assert!(!service("vietcombank").unwrap().matches("cong thuong"));
    }
}
