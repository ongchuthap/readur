//! What names an account at its service, how two of them are compared, and where one is on the web.

use std::sync::LazyLock;

use regex::Regex;

use super::identifiers;
use super::links::{self, Link};
use super::recognise;
use super::services::{IdKind, Normal, Service, Strength};
use super::vietqr::Transfer;

/// Shortest and longest numbers a phone can have.
const PHONE_DIGITS: std::ops::RangeInclusive<usize> = 8..=15;

/// What names an account at its service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub kind: IdKind,
    /// Without spaces, links or the name of the service.
    pub text: String,
    /// The form it is compared in.
    pub norm: String,
}

impl Identity {
    /// `None` when `text` cannot be a `kind` of `service`.
    pub(super) fn new(service: &Service, kind: IdKind, text: &str) -> Option<Self> {
        let text = match kind {
            IdKind::Phone => phone(text)?,
            IdKind::Email => email(text)?.to_string(),
            IdKind::Handle | IdKind::UserId => {
                let handle = text.trim().trim_start_matches('@').trim_end_matches('/');
                Some(handle).filter(|h| is_word(h))?.to_string()
            }
            IdKind::AccountNumber => account_number(text)?,
            IdKind::CardLast4 => {
                let digits: String = text.chars().filter(char::is_ascii_digit).collect();
                Some(digits).filter(|d| d.len() == 4)?
            }
            IdKind::WalletAddress => Some(text.trim()).filter(|w| is_word(w))?.to_string(),
            IdKind::Url => links::web(text)?.to_string(),
            IdKind::Label => text.trim().to_string(),
            _ => {
                let code = text.trim();
                let has_digit = code.chars().any(|c| c.is_ascii_digit());
                Some(code).filter(|_| has_digit)?.to_string()
            }
        };
        let norm = normalized(service, kind, &text);
        (!norm.is_empty()).then_some(Self { kind, text, norm })
    }
}

fn is_word(text: &str) -> bool {
    !text.is_empty() && text.chars().count() <= 100 && !text.contains(char::is_whitespace)
}

fn phone(text: &str) -> Option<String> {
    let only_a_number = text
        .chars()
        .all(|c| c.is_ascii_digit() || c.is_whitespace() || "+-.()".contains(c));
    let digits = text.chars().filter(char::is_ascii_digit).count();
    (only_a_number && PHONE_DIGITS.contains(&digits)).then(|| identifiers::phone(text))
}

fn email(text: &str) -> Option<&str> {
    let text = text.trim();
    let (name, domain) = text.split_once('@')?;
    let fits = !name.is_empty()
        && is_word(text)
        && domain.contains('.')
        && domain
            .chars()
            .all(|c| c.is_alphanumeric() || ".-".contains(c));
    fits.then_some(text)
}

/// Digits, which may stand in groups, or one word of letters and digits.
fn account_number(text: &str) -> Option<String> {
    let compact: String = text
        .chars()
        .filter(|c| !c.is_whitespace() && !".-".contains(*c))
        .collect();
    let digits = compact.bytes().all(|b| b.is_ascii_digit());
    let fits = (4..=34).contains(&compact.len())
        && compact.bytes().all(|b| b.is_ascii_alphanumeric())
        && (digits || is_word(text.trim()));
    fits.then_some(compact)
}

fn normalized(service: &Service, kind: IdKind, text: &str) -> String {
    let alphanumeric = || {
        text.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_uppercase)
            .collect()
    };
    match (kind, service.normalize) {
        (IdKind::Phone, _) => identifiers::phone(text),
        (IdKind::Email, normal) => mailbox(text, normal == Normal::Gmail),
        (IdKind::Handle | IdKind::UserId, Normal::Facebook) => text.to_lowercase().replace('.', ""),
        (IdKind::Handle, _) => text.to_lowercase(),
        // A number beside a handle is of the service's own making, and its case counts.
        (IdKind::UserId, _) if service.id != kind => text.into(),
        (_, Normal::Digits) => text.chars().filter(char::is_ascii_digit).collect(),
        (_, Normal::Alnum) => alphanumeric(),
        (_, Normal::Handle) => text.to_lowercase(),
        _ => text.into(),
    }
}

fn mailbox(email: &str, gmail: bool) -> String {
    let lower = email.to_lowercase();
    match lower.split_once('@') {
        Some((name, "gmail.com" | "googlemail.com")) if gmail => {
            let name = name.split('+').next().unwrap_or(name);
            format!("{}@gmail.com", name.replace('.', ""))
        }
        _ => lower,
    }
}

/// The forms the identifier of an account can have that is this phone number or email.
pub fn contact_forms(contact: &str) -> Vec<String> {
    let mut forms = vec![contact.to_string()];
    let gmail = mailbox(contact, true);
    if gmail != contact {
        forms.push(gmail);
    }
    forms
}

/// Whether `number` can be a Vietnamese mobile phone, which many banks and wallets also let their
/// customers use as an account number.
pub fn is_mobile(number: &str) -> bool {
    static MOBILE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^0[35789]\d{8}$").expect("valid pattern"));
    MOBILE.is_match(number)
}

impl Service {
    /// The account that `text` names: a link, or an identifier with or without the service's own
    /// name and words like "account number" around it.
    pub fn identify(&self, text: &str) -> Option<Identity> {
        if let Some(url) = links::first_in(text) {
            return match links::read(&url, Some(self)) {
                Link::Account(service, identity) if service.key == self.key => Some(identity),
                _ => Identity::new(self, IdKind::Url, url.as_str())
                    .filter(|_| self.id == IdKind::Url),
            };
        }
        let whole = text.trim().trim_start_matches('@');
        if self.format.as_ref().is_some_and(|f| f.0.is_match(whole)) {
            return Identity::new(self, self.id, whole);
        }
        recognise::identifier_in(self, text)
    }

    /// How sure `identity` makes its holder.
    pub fn strength_of(&self, identity: &Identity) -> Strength {
        let fixed = self
            .strength_id
            .filter(|_| identity.kind == IdKind::UserId && self.id != IdKind::UserId);
        match fixed.unwrap_or(self.strength) {
            Strength::Strong if is_mobile(&identity.norm) => Strength::Medium,
            strength => strength,
        }
    }

    pub(super) fn url_has_server(&self) -> bool {
        self.url
            .as_ref()
            .is_some_and(|url| url.contains("{server}"))
    }

    /// The account's page on the web, for services that have one.
    pub fn address(&self, identity: &Identity) -> Option<String> {
        if identity.kind == IdKind::Url {
            return Some(identity.text.clone());
        }
        let encoded = |value: &str| urlencoding::encode(value).into_owned();
        let (user, server) = match identity.text.rsplit_once('@') {
            Some((user, server)) if self.url_has_server() => (user, server),
            _ => (identity.text.as_str(), ""),
        };
        let international = match identity.norm.strip_prefix('0') {
            Some(national) => format!("84{national}"),
            None => identity.norm.clone(),
        };
        let values = match identity.kind {
            IdKind::Handle => vec![("{handle}", encoded(user)), ("{server}", encoded(server))],
            IdKind::UserId => vec![("{id}", encoded(user))],
            IdKind::Phone => vec![
                ("{phone}", encoded(&identity.norm)),
                ("{phone84}", encoded(&international)),
            ],
            _ => return None,
        };
        let pattern = [&self.url, &self.url_id]
            .into_iter()
            .flatten()
            .find(|url| values.iter().any(|(key, _)| url.contains(key)))?;
        let filled = values
            .iter()
            .fold(pattern.clone(), |url, (key, value)| url.replace(key, value));
        links::web(&filled).map(String::from)
    }

    /// Whether `identity` has the shape this service gives its accounts.
    pub fn fits(&self, identity: &Identity) -> bool {
        self.format.as_ref().is_none_or(|format| {
            identity.kind != self.id
                || format.0.is_match(&identity.text)
                || format.0.is_match(&identity.norm)
        })
    }
}

/// Whether two records with this same account may be one: it is a person's own and not a home's,
/// a class's or a mere login.
pub fn tells_holder(field: &str, service: Option<&Service>, value: &str) -> bool {
    let Some(service) = service else {
        return field == "bank_account";
    };
    let strength = service.identify(value).map(|i| service.strength_of(&i));
    matches!(strength, Some(Strength::Strong | Strength::Medium))
}

/// What a value recorded about an account says.
#[derive(Debug, Clone, Default)]
pub struct Account {
    pub service: Option<&'static Service>,
    pub identity: Option<Identity>,
    /// The bank account in a payment code that was given for a value.
    pub transfer: Option<Transfer>,
}

/// Reads an account from what was recorded: its service, who else provides it, and the value. The
/// error says what is wrong.
pub fn read(
    service: Option<&str>,
    issuer: Option<&str>,
    value: Option<&str>,
) -> Result<Account, String> {
    let chosen = match service {
        Some(name) => Some(super::services::named(name).ok_or_else(|| {
            format!("\"{name}\" is not a known service; leave the service out and name it as the issuer")
        })?),
        None => None,
    };
    let issuer = issuer.and_then(super::services::named);
    let Some(value) = value else {
        return Ok(Account {
            service: chosen.or(issuer),
            ..Account::default()
        });
    };
    if let Some(payload) = super::vietqr::parse(value) {
        let transfer = recognise::payable(payload)?;
        let service = super::services::with_bin(&transfer.bin);
        return Ok(Account {
            identity: service.and_then(|s| s.identify(&transfer.account)),
            service,
            transfer: Some(transfer),
        });
    }
    if let Some(url) = links::first_in(value) {
        let service = match links::read(&url, chosen) {
            Link::Account(found, _) | Link::Short(found) => match chosen {
                Some(c) if c.key != found.key && c.id != IdKind::Url => {
                    return Err(format!("The link is of {}, not {}", found.name, c.name));
                }
                _ => chosen.or(Some(found)),
            },
            Link::Page(_) | Link::Elsewhere => chosen.or(issuer),
        };
        return Ok(Account {
            service,
            identity: service.and_then(|s| s.identify(value)),
            transfer: None,
        });
    }
    let named = || recognise::named_in(value).map(|(service, _)| service);
    let service = chosen.or(issuer).or_else(named);
    Ok(Account {
        service,
        identity: service.and_then(|s| s.identify(value)),
        transfer: None,
    })
}

#[cfg(test)]
mod tests {
    use super::super::services::service;
    use super::*;

    fn norm(key: &str, text: &str) -> Option<String> {
        service(key).unwrap().identify(text).map(|i| i.norm)
    }

    fn address(key: &str, text: &str) -> Option<String> {
        let service = service(key).unwrap();
        service.address(&service.identify(text)?)
    }

    #[test]
    fn one_account_has_one_form() {
        for (key, texts, wanted) in [
            (
                "zalo",
                &[
                    "0900 000 001",
                    "+84 900.000.001",
                    "https://zalo.me/84900000001",
                    "Zalo: 0900000001 (mẹ)",
                ][..],
                "0900000001",
            ),
            (
                "zalo",
                &["an.nguyen85", "https://zalo.me/an.nguyen85"],
                "an.nguyen85",
            ),
            (
                "facebook",
                &[
                    "an.nguyen",
                    "@An.Nguyen",
                    "annguyen/",
                    "https://m.facebook.com/An.Nguyen?ref=x",
                ],
                "annguyen",
            ),
            (
                "vietcombank",
                &[
                    "0011 0000 12345",
                    "0011.0000.12345",
                    "STK 0011000012345 tại VCB",
                    "Vietcombank 0011000012345 NGUYEN VAN AN",
                ],
                "0011000012345",
            ),
            (
                "google",
                &["An.Nguyen+hd@gmail.com", "annguyen@googlemail.com"],
                "annguyen@gmail.com",
            ),
            (
                "microsoft",
                &["An.Nguyen@outlook.com"],
                "an.nguyen@outlook.com",
            ),
            ("visa", &["1234", "•••• 1234", "Visa 1234"], "1234"),
            (
                "evn_hanoi",
                &["PD10 AA0431952", "Mã KH: pd10aa0431952"],
                "PD10AA0431952",
            ),
            (
                "youtube",
                &["UCabcdefghijklmnopqrstuv"],
                "UCabcdefghijklmnopqrstuv",
            ),
            ("matrix", &["@an:example.org"], "an:example.org"),
            ("paypal", &["an@example.com"], "an@example.com"),
        ] {
            for text in texts {
                assert_eq!(norm(key, text).as_deref(), Some(wanted), "{key} {text}");
            }
        }
    }

    #[test]
    fn a_name_is_not_an_identifier() {
        assert_eq!(norm("facebook", "Nguyễn Văn An"), None);
        assert_eq!(norm("vietcombank", "NGUYEN VAN AN"), None);
        assert_eq!(norm("visa", "thẻ của mẹ"), None);
        assert_eq!(
            norm("facebook", "https://www.facebook.com/groups/123456789012"),
            None
        );
        assert_eq!(norm("momo", "ví chung"), None);
    }

    #[test]
    fn addresses_come_from_the_pattern_and_are_encoded() {
        for (key, text, wanted) in [
            ("zalo", "+84 900 000 001", "https://zalo.me/0900000001"),
            ("whatsapp", "0900000001", "https://wa.me/84900000001"),
            ("whatsapp", "+1 415 555 0100", "https://wa.me/14155550100"),
            (
                "facebook",
                "An.Nguyen",
                "https://www.facebook.com/An.Nguyen",
            ),
            (
                "facebook",
                "https://m.facebook.com/profile.php?id=100000000000001",
                "https://www.facebook.com/profile.php?id=100000000000001",
            ),
            (
                "linkedin",
                "nguyễn-an",
                "https://www.linkedin.com/in/nguy%E1%BB%85n-an",
            ),
            (
                "github",
                "an/../../x?y#z",
                "https://github.com/an%2F..%2F..%2Fx%3Fy%23z",
            ),
            ("wordpress", "annguyen", "https://annguyen.wordpress.com/"),
            (
                "mastodon",
                "an@mastodon.example",
                "https://mastodon.example/@an",
            ),
            (
                "matrix",
                "an:example.org",
                "https://matrix.to/#/@an%3Aexample.org",
            ),
            (
                "voz",
                "https://voz.vn/u/an.12345/",
                "https://voz.vn/u/12345/",
            ),
        ] {
            assert_eq!(address(key, text).as_deref(), Some(wanted), "{key} {text}");
        }
        assert_eq!(address("wordpress", "evil.example/x"), None);
        assert_eq!(address("vietcombank", "0011000012345"), None);
        assert_eq!(address("viber", "0900000001"), None);
    }

    #[test]
    fn a_number_that_is_also_a_phone_proves_less() {
        let strength = |key: &str, text: &str| {
            let service = service(key).unwrap();
            service.strength_of(&service.identify(text).unwrap())
        };
        assert_eq!(strength("mb_bank", "0011000012345"), Strength::Strong);
        assert_eq!(strength("mb_bank", "0900000001"), Strength::Medium);
        assert_eq!(strength("facebook", "an.nguyen"), Strength::Medium);
        assert_eq!(
            strength(
                "facebook",
                "https://facebook.com/profile.php?id=100000000000001"
            ),
            Strength::Strong
        );
        assert_eq!(strength("netflix", "an@example.com"), Strength::None);
        assert_eq!(strength("evn_hanoi", "PD10AA0431952"), Strength::Household);
    }

    #[test]
    fn the_service_is_the_one_said_or_the_one_recognised() {
        let key = |service, issuer, value| {
            read(service, issuer, value).map(|a| a.service.map(|s| s.key.as_str()))
        };
        assert_eq!(
            key(Some("VCB"), None, Some("0011000012345")),
            Ok(Some("vietcombank"))
        );
        assert_eq!(
            key(None, Some("Techcombank"), Some("1900001234")),
            Ok(Some("techcombank"))
        );
        assert_eq!(
            key(None, None, Some("https://zalo.me/0900000001")),
            Ok(Some("zalo"))
        );
        assert_eq!(key(None, None, Some("Zalo 0900000001")), Ok(Some("zalo")));
        assert_eq!(key(None, None, Some("0011000012345")), Ok(None));
        assert_eq!(key(Some("netflix"), None, None), Ok(Some("netflix")));
        assert!(key(Some("Tiệm vàng"), None, None).is_err());
        assert!(key(Some("facebook"), None, Some("https://zalo.me/0900000001")).is_err());
    }
}
