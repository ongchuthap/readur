//! One statement about a party: how it is checked before it is stored.

use std::fmt;

use uuid::Uuid;

use super::catalogue::{self, Field, FieldShape, PartyKind};
use super::secrets::{self, Secret};
use super::{accounts, identifiers, links};
use crate::models::parties::FactInput;
use crate::models::party_accounts::{AccountDetails, Login};
use crate::utils::bounds::check_text;

const MAX_VALUE_CHARS: usize = 10_000;
/// Longest value of a name, number, date or address.
const MAX_SHORT_CHARS: usize = 500;
/// Phone numbers and emails one account can be opened with.
const MAX_LOGINS: usize = 20;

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
    /// Key of the service an account is with.
    pub service: Option<String>,
    /// Set on every account.
    pub details: Option<AccountDetails>,
    pub logins: Vec<Login>,
    pub origin: Origin,
    pub proposed: bool,
}

/// Why a fact cannot be recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    Invalid(String),
    /// A member of it holds something that is never stored. What it holds is not repeated.
    Secret {
        member: &'static str,
        secret: Secret,
    },
}

impl From<String> for Refusal {
    fn from(message: String) -> Self {
        Self::Invalid(message)
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Invalid(message) => f.write_str(message),
            Self::Secret {
                member,
                secret: Secret::CardNumber | Secret::CardCode,
            } => write!(f, "The {member} holds a full card number or its security code. Only the last 4 digits of a card are stored"),
            Self::Secret { member, secret } => write!(f, "The {member} holds {secret}. Passwords, PINs, codes and keys are never stored; write where it is kept in details.vault_ref"),
        }
    }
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

    /// Checks `input` against the catalogue.
    pub fn read(kind: PartyKind, input: FactInput) -> Result<Self, Refusal> {
        let mut field = catalogue::field(kind, &input.field).ok_or_else(|| {
            format!(
                "\"{}\" is not a field of a {}; see the catalogue, or use {} with a label",
                input.field,
                kind.as_str(),
                catalogue::CUSTOM
            )
        })?;
        refuse_secrets(&input)?;
        if field.shape != FieldShape::Account && speaks_of_an_account(&input) {
            let message = format!(
                "{} is no account; only accounts have a service, details and logins",
                field.key
            );
            return Err(message.into());
        }
        let mut value = line("value", input.value, max_value(field))?;
        let mut start = line("start", input.start, MAX_SHORT_CHARS)?;
        let issuer = line("issuer", input.issuer, MAX_SHORT_CHARS)?;
        if field.shape == FieldShape::Date && start.is_none() {
            start = value.take();
        }
        let mut norm = None;
        let (mut service, mut details, mut logins) = (None, None, Vec::new());
        if field.shape == FieldShape::Account {
            let named = line("service", input.service, MAX_SHORT_CHARS)?;
            let account = accounts::read(named.as_deref(), issuer.as_deref(), value.as_deref())?;
            if let Some(service) = account.service {
                field = catalogue::field(kind, &service.category().field).unwrap_or(field);
            }
            value = account.transfer.map(|t| t.account).or(value);
            norm = account.identity.map(|identity| identity.norm);
            service = account.service.map(|s| s.key.clone());
            details = Some(checked_details(input.details.unwrap_or_default())?);
            logins = input.logins.unwrap_or_default();
            if logins.len() > MAX_LOGINS {
                return Err(format!("An account has at most {MAX_LOGINS} logins").into());
            }
        }
        let fact = Self {
            label: line("label", input.label, MAX_SHORT_CHARS)?
                .filter(|_| field.key == catalogue::CUSTOM),
            norm: norm.or_else(|| {
                let value = value.as_deref()?;
                identifiers::normalize(field, value)
            }),
            value: value.unwrap_or_default(),
            related_party_id: input
                .related_party_id
                .filter(|_| matches!(field.shape, FieldShape::Relation | FieldShape::Account)),
            start,
            end: line("end", input.end, MAX_SHORT_CHARS)?,
            place: line("place", input.place, MAX_SHORT_CHARS)?,
            number: line("number", input.number, MAX_SHORT_CHARS)?,
            issuer,
            note: line("note", input.note, MAX_VALUE_CHARS)?,
            document_id: input.document_id,
            field: field.key.clone(),
            service,
            details,
            logins,
            ..Self::default()
        };
        if fact.field == catalogue::CUSTOM && fact.label.is_none() {
            return Err("A custom field needs a label".to_string().into());
        }
        if !fact.says_something() {
            return Err(format!("{} has no value", fact.field).into());
        }
        Ok(fact)
    }

    fn says_something(&self) -> bool {
        let details = self.details.as_ref();
        !self.value.is_empty()
            || self.related_party_id.is_some()
            || self.document_id.is_some()
            || self.service.is_some()
            || !self.logins.is_empty()
            || details.is_some_and(|d| *d != AccountDetails::default())
            || [
                &self.start,
                &self.end,
                &self.place,
                &self.number,
                &self.note,
            ]
            .iter()
            .any(|v| v.is_some())
    }
}

fn speaks_of_an_account(input: &FactInput) -> bool {
    let details = input.details.as_ref();
    input
        .service
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty())
        || details.is_some_and(|d| *d != AccountDetails::default())
        || input.logins.as_ref().is_some_and(|l| !l.is_empty())
}

fn max_value(field: &Field) -> usize {
    let long = matches!(field.shape, FieldShape::Text | FieldShape::Event);
    if long && !field.key.starts_with("name.") {
        MAX_VALUE_CHARS
    } else {
        MAX_SHORT_CHARS
    }
}

/// `value` without space around it, `None` when nothing is left.
fn line(name: &str, value: Option<String>, max: usize) -> Result<Option<String>, String> {
    let value = value
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());
    match &value {
        Some(v) if !check_text(v, max) => Err(format!("{name} is longer than {max} characters")),
        _ => Ok(value),
    }
}

fn checked_details(details: AccountDetails) -> Result<AccountDetails, String> {
    let short = |name, value| line(name, value, MAX_SHORT_CHARS);
    let link = short("link", details.link)?;
    if link.as_deref().is_some_and(|l| links::web(l).is_none()) {
        return Err("The link is not a web address (https://…)".into());
    }
    Ok(AccountDetails {
        display_name: short("display_name", details.display_name)?,
        holder: short("holder", details.holder)?,
        link,
        recovery_hint: short("recovery_hint", details.recovery_hint)?,
        vault_ref: short("vault_ref", details.vault_ref)?,
        ..details
    })
}

/// Refuses a fact with a password or key in any of its members.
fn refuse_secrets(input: &FactInput) -> Result<(), Refusal> {
    // A label says what the value is: "PIN" beside "1234"
    let labelled = input
        .label
        .as_ref()
        .zip(input.value.as_ref())
        .map(|(label, value)| format!("{label}: {value}"));
    let details = input.details.as_ref();
    let members = [
        ("label", input.label.as_ref()),
        ("value", input.value.as_ref()),
        ("value", labelled.as_ref()),
        ("start", input.start.as_ref()),
        ("end", input.end.as_ref()),
        ("place", input.place.as_ref()),
        ("number", input.number.as_ref()),
        ("issuer", input.issuer.as_ref()),
        ("note", input.note.as_ref()),
        ("service", input.service.as_ref()),
        (
            "details.display_name",
            details.and_then(|d| d.display_name.as_ref()),
        ),
        ("details.holder", details.and_then(|d| d.holder.as_ref())),
        ("details.link", details.and_then(|d| d.link.as_ref())),
        (
            "details.recovery_hint",
            details.and_then(|d| d.recovery_hint.as_ref()),
        ),
        (
            "details.vault_ref",
            details.and_then(|d| d.vault_ref.as_ref()),
        ),
    ];
    let held = members
        .into_iter()
        .find_map(|(member, text)| Some((member, secrets::find(text?)?)));
    match held {
        Some((member, secret)) => Err(Refusal::Secret { member, secret }),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(field: &str, value: &str) -> Result<NewFact, Refusal> {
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
        let unknown = read("shoe_size", "42").unwrap_err().to_string();
        assert!(unknown.contains("not a field"));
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

    #[test]
    fn an_account_goes_where_its_service_belongs() {
        let fact = read("account", "https://zalo.me/84900000001").unwrap();
        assert_eq!(fact.field, "messaging");
        assert_eq!(fact.service.as_deref(), Some("zalo"));
        // The value stays as given; only its compared form is the number.
        assert_eq!(fact.value, "https://zalo.me/84900000001");
        assert_eq!(fact.norm.as_deref(), Some("0900000001"));
        assert_eq!(fact.details, Some(AccountDetails::default()));

        let bank = NewFact::read(
            PartyKind::Organization,
            FactInput {
                field: "account".into(),
                service: Some("VCB".into()),
                value: Some("0011 0000 12345".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            (&*bank.field, bank.norm.as_deref()),
            ("bank_account", Some("0011000012345"))
        );
        // Other fields have no service, and say so.
        let phone = NewFact::read(
            PartyKind::Person,
            FactInput {
                field: "phone".into(),
                service: Some("zalo".into()),
                value: Some("0900000001".into()),
                ..Default::default()
            },
        );
        assert!(phone.unwrap_err().to_string().contains("no account"));
    }

    #[test]
    fn a_payment_code_becomes_its_account_number() {
        let code = "00020101021138570010A00000072701270006970436011300110000123450208QRIBFTTA53037045802VN6304E2C8";
        let fact = read("account", code).unwrap();
        assert_eq!(fact.value, "0011000012345");
        assert_eq!(fact.service.as_deref(), Some("vietcombank"));
        assert!(read("account", &code.replace("E2C8", "E2C9")).is_err());
    }

    #[test]
    fn an_account_may_be_known_by_its_service_alone() {
        let named = FactInput {
            field: "account".into(),
            service: Some("Netflix".into()),
            ..Default::default()
        };
        let fact = NewFact::read(PartyKind::Person, named).unwrap();
        assert_eq!((&*fact.value, fact.norm), ("", None));
        assert!(read("account", "").is_err());
    }

    #[test]
    fn a_secret_is_refused_in_any_member_and_not_repeated() {
        let refused = |change: fn(&mut FactInput)| {
            let mut input = FactInput {
                field: "account".into(),
                service: Some("zalo".into()),
                value: Some("0900000001".into()),
                ..Default::default()
            };
            change(&mut input);
            match NewFact::read(PartyKind::Person, input) {
                Err(why @ Refusal::Secret { member, .. }) => {
                    assert!(!why.to_string().contains("Hoa2019"), "{why}");
                    Some(member)
                }
                _ => None,
            }
        };
        assert_eq!(refused(|_| ()), None);
        assert_eq!(
            refused(|i| i.note = Some("mật khẩu: Hoa2019".into())),
            Some("note")
        );
        assert_eq!(
            refused(|i| i.value = Some("0900000001 mk Hoa2019".into())),
            Some("value")
        );
        let recovery = |i: &mut FactInput| {
            i.details = Some(AccountDetails {
                recovery_hint: Some("mã khôi phục 1234-5678".into()),
                ..Default::default()
            });
        };
        assert_eq!(refused(recovery), Some("details.recovery_hint"));
        let kept = |i: &mut FactInput| {
            i.details = Some(AccountDetails {
                vault_ref: Some("KeePass: Gia đình › Zalo mẹ".into()),
                ..Default::default()
            });
        };
        assert_eq!(refused(kept), None);
        let labelled = |i: &mut FactInput| {
            i.field = catalogue::CUSTOM.into();
            i.label = Some("Mật khẩu".into());
            i.value = Some("Hoa2019".into());
        };
        assert_eq!(refused(labelled), Some("value"));
    }

    #[test]
    fn a_link_that_is_no_web_address_is_refused() {
        for (link, right) in [
            ("https://zaloapp.com/qr/p/abc", true),
            ("javascript:alert(1)", false),
        ] {
            let input = FactInput {
                field: "account".into(),
                service: Some("zalo".into()),
                details: Some(AccountDetails {
                    link: Some(link.into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            assert_eq!(
                NewFact::read(PartyKind::Person, input).is_ok(),
                right,
                "{link}"
            );
        }
    }
}
