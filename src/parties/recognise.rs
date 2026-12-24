//! What a pasted line says about an account: a link, a payment code, or a service's name beside a
//! number or user name.

use std::sync::LazyLock;

use serde::Serialize;
use ts_rs::TS;
use utoipa::ToSchema;

use super::accounts::{is_mobile, Identity};
use super::identifiers::MIN_IDENTIFIER_CHARS;
use super::links::{self, Link};
use super::services::{self, IdKind, Service, BY_NAME};
use super::vietqr::{self, Payload, Transfer};
use crate::utils::accents::plain_words;

/// Bank account numbers that wallets make up for one payment.
const COLLECTION_PREFIXES: [&str; 2] = ["99MM", "99ZP"];
/// Words around an identifier that are not part of it.
const LABELS: &str = "so tai khoan stk tk tknh nick nickname acc account number no id user username \
    sdt dt dien thoai phone tel mobile ngan hang nh bank vi trang ca nhan link ma khach kh makh hop \
    dong hd bien ten cua la o mst thue email mail e a c chu ctk the chi nhanh";
/// Words that a bank or wallet follows.
const BEFORE_A_NAME: [&str; 6] = ["tai", "hang", "nh", "bank", "vi", "o"];
/// Shorter names, and those that are common words too, need one of the words above.
const TELLING_NAME: usize = 4;

/// What is wrong with a pasted link or code, or why it names no account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum NotAnAccount {
    /// Another page of the service: a group, a post.
    OtherPage,
    /// A short link says whose it is only to someone who opens it, and it is not opened here.
    ShortLink,
    /// The payment code has a wrong checksum.
    MisreadCode,
    /// The payment code is of a shop or a card and holds no account.
    NoAccountInCode,
    /// The number was made up for one payment and is not the receiver's own.
    CollectionNumber,
}

/// An account read from a line somebody pasted.
#[derive(Debug, Clone, Default, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct Recognised {
    /// Key of the service, when it is known.
    pub service: Option<String>,
    /// The catalogue field the account belongs in.
    pub field: Option<String>,
    pub id_kind: Option<IdKind>,
    /// The number, user name or address, without the rest of the line.
    pub identifier: Option<String>,
    /// The account's own page, built from the identifier.
    pub url: Option<String>,
    /// Name of the account's holder.
    pub holder: Option<String>,
    /// The name it shows, when the line has one in place of a user name.
    pub display_name: Option<String>,
    /// Amount and message a payment code asks for.
    pub amount: Option<String>,
    pub message: Option<String>,
    pub problem: Option<NotAnAccount>,
}

/// A word of a line.
struct Word<'t> {
    text: &'t str,
    start: usize,
    plain: String,
}

impl Word<'_> {
    fn end(&self) -> usize {
        self.start + self.text.len()
    }
}

fn words(text: &str) -> Vec<Word<'_>> {
    let parts = text.split(|c: char| c.is_whitespace() || ":;,|()[]\"“”=".contains(c));
    parts
        .map(|part| part.trim_matches(['.', '-', '–', '/', '•', '*']))
        .filter(|part| !part.is_empty())
        .map(|part| Word {
            text: part,
            start: part.as_ptr() as usize - text.as_ptr() as usize,
            plain: plain_words(part),
        })
        .collect()
}

/// A service named in a text.
pub struct Named {
    pub service: &'static Service,
    /// Where, in bytes.
    pub start: usize,
    pub end: usize,
    first_word: usize,
    last_word: usize,
}

/// Words in the longest name of a service.
static LONGEST_NAME: LazyLock<usize> = LazyLock::new(|| {
    let counts = BY_NAME.keys().map(|name| name.split(' ').count());
    counts.max().unwrap_or_default()
});

/// The services `text` names, the longest name at each place. In a line somebody typed, a short
/// name counts at either end, or in capitals after a long number; in a document it has to follow a
/// word like "bank" or stand before a colon.
fn names_in(text: &str, words: &[Word], typed: bool) -> Vec<Named> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < words.len() {
        let longest = (1..=(*LONGEST_NAME).min(words.len() - at)).rev();
        let named = longest.into_iter().find_map(|count| {
            let part = &words[at..at + count];
            let plain: Vec<&str> = part.iter().map(|w| w.plain.as_str()).collect();
            let plain = plain.join(" ");
            let service = BY_NAME.get(&plain).copied()?;
            let end = words[at + count - 1].end();
            let after_number = at > 0
                && is_long_number(&words[at - 1])
                && part.iter().all(|w| w.text.chars().all(char::is_uppercase));
            let telling = !service.ambiguous && plain.chars().count() >= TELLING_NAME;
            let introduced = at > 0 && BEFORE_A_NAME.contains(&words[at - 1].plain.as_str())
                || text[end..].starts_with(':')
                || typed && (at == 0 || at + count == words.len() || after_number);
            (telling || introduced).then_some((service, count, end))
        });
        let Some((service, count, end)) = named else {
            at += 1;
            continue;
        };
        found.push(Named {
            service,
            start: words[at].start,
            end,
            first_word: at,
            last_word: at + count - 1,
        });
        at += count;
    }
    found
}

fn is_long_number(word: &Word) -> bool {
    word.text.len() >= MIN_IDENTIFIER_CHARS && word.text.bytes().all(|b| b.is_ascii_digit())
}

/// The services a document names in `text`.
pub fn services_in(text: &str) -> Vec<Named> {
    names_in(text, &words(text), false)
}

/// The service a typed line names, with the account if it has one there. A line that is about
/// something else and only mentions a service names none.
pub fn named_in(text: &str) -> Option<(&'static Service, Option<Identity>)> {
    let words = words(text);
    let mut names = names_in(text, &words, true);
    names.sort_by_key(|n| std::cmp::Reverse(n.end - n.start));
    let with_account = names.iter().find_map(|n| {
        let identity = n.service.identify(text)?;
        Some((n.service, Some(identity)))
    });
    with_account.or_else(|| {
        let alone = names.iter().find(|n| {
            let around = words[..n.first_word]
                .iter()
                .chain(&words[n.last_word + 1..]);
            around.clone().all(is_label)
        });
        alone.map(|n| (n.service, None))
    })
}

fn is_label(word: &Word) -> bool {
    static KNOWN: LazyLock<Vec<&str>> = LazyLock::new(|| LABELS.split_whitespace().collect());
    !word.text.starts_with('@') && word.plain.split(' ').all(|w| KNOWN.contains(&w))
}

/// The words of `text` that are neither a name of `service` nor a label, in runs of neighbours.
fn rest_of<'w, 't>(service: &Service, text: &'t str, words: &'w [Word<'t>]) -> Vec<&'w Word<'t>> {
    let names = names_in(text, words, true);
    let own: Vec<&Named> = names
        .iter()
        .filter(|n| n.service.key == service.key)
        .collect();
    let named = |at: usize| {
        own.iter()
            .any(|n| (n.first_word..=n.last_word).contains(&at))
    };
    words
        .iter()
        .enumerate()
        .filter(|(at, word)| !named(*at) && !is_label(word))
        .map(|(_, word)| word)
        .collect()
}

/// The identifier of an account with `service` in a line that may also have the service's name,
/// labels and the holder's name.
pub(super) fn identifier_in(service: &Service, text: &str) -> Option<Identity> {
    let words = words(text);
    let rest = rest_of(service, text, &words);
    let numbered = service.also.contains(&IdKind::UserId) && service.id != IdKind::UserId;
    let number = rest.iter().find(|w| numbered && is_user_number(w.text));
    if let Some(number) = number {
        return Identity::new(service, IdKind::UserId, number.text);
    }
    std::iter::once(&service.id)
        .chain(&service.also)
        .find_map(|kind| read_as(service, *kind, text, &rest))
}

/// Whether a word is a number a service gave an account and not a user name.
fn is_user_number(word: &str) -> bool {
    let digits = word.len() >= 9 && word.bytes().all(|b| b.is_ascii_digit());
    // A YouTube channel
    let channel = word.len() == 24 && word.starts_with("UC");
    digits || channel
}

fn read_as(service: &Service, kind: IdKind, text: &str, rest: &[&Word]) -> Option<Identity> {
    let one = |word: &Word| Identity::new(service, kind, word.text);
    match kind {
        IdKind::Phone => digit_runs(rest)
            .iter()
            .find_map(|run| Identity::new(service, kind, run)),
        IdKind::AccountNumber => {
            let runs = digit_runs(rest);
            let mixed = rest.iter().map(|w| w.text.to_string());
            let mixed = mixed.filter(|w| w.contains(|c: char| c.is_ascii_digit()));
            let longest = runs.into_iter().chain(mixed).max_by_key(String::len);
            longest
                .and_then(|number| Identity::new(service, kind, &number))
                .or_else(|| rest.iter().find(|_| rest.len() == 1).and_then(|w| one(w)))
        }
        IdKind::Email => rest.iter().find_map(|w| one(w)),
        IdKind::Handle | IdKind::UserId => {
            let marked = rest.iter().find(|w| w.text.starts_with('@'));
            let only = rest.first().filter(|_| rest.len() == 1);
            marked.or(only).and_then(|w| one(w))
        }
        IdKind::WalletAddress => rest
            .iter()
            .filter(|w| w.text.len() > 25)
            .find_map(|w| one(w)),
        IdKind::CardLast4 => {
            let four = |w: &&&Word| w.text.len() == 4;
            rest.iter().filter(four).find_map(|w| one(w))
        }
        IdKind::Url => None,
        IdKind::Label => Identity::new(service, kind, text),
        _ => {
            let whole: Vec<&str> = rest.iter().map(|w| w.text).collect();
            Identity::new(service, kind, &whole.join(" "))
        }
    }
}

/// Numbers written in one or more groups of digits.
fn digit_runs(words: &[&Word]) -> Vec<String> {
    let is_digits = |w: &&Word| {
        let mut chars = w.text.chars();
        chars.all(|c| c.is_ascii_digit() || "+.-".contains(c))
    };
    words
        .split(|w| !is_digits(w))
        .filter(|run| !run.is_empty())
        .map(|run| run.iter().map(|w| w.text).collect::<Vec<_>>().join(" "))
        .collect()
}

/// The account a payment code pays, unless it is not its receiver's own.
pub(super) fn payable(payload: Payload) -> Result<Transfer, String> {
    match payload_problem(&payload) {
        Some(NotAnAccount::MisreadCode) => {
            Err("The payment code is damaged: its checksum is wrong".into())
        }
        Some(NotAnAccount::CollectionNumber) => Err(
            "The number in this payment code was made for one payment and is not the receiver's own"
                .into(),
        ),
        Some(_) => Err("The payment code holds no bank account".into()),
        None => match payload {
            Payload::Transfer(transfer) => Ok(transfer),
            Payload::NoAccount | Payload::Broken => Err("The payment code holds no bank account".into()),
        },
    }
}

fn payload_problem(payload: &Payload) -> Option<NotAnAccount> {
    match payload {
        Payload::Transfer(t) => COLLECTION_PREFIXES
            .iter()
            .any(|prefix| t.account.starts_with(prefix))
            .then_some(NotAnAccount::CollectionNumber),
        Payload::NoAccount => Some(NotAnAccount::NoAccountInCode),
        Payload::Broken => Some(NotAnAccount::MisreadCode),
    }
}

/// The account the first link in `text` goes to.
pub fn linked_account(text: &str) -> Option<(&'static Service, Identity)> {
    match links::read(&links::first_in(text)?, None) {
        Link::Account(service, identity) => Some((service, identity)),
        _ => None,
    }
}

/// The service of a link or payment code; `None` for any other text.
pub fn linked_service(text: &str) -> Option<&'static Service> {
    if let Some(Payload::Transfer(transfer)) = vietqr::parse(text) {
        return services::with_bin(&transfer.bin);
    }
    match links::read(&links::first_in(text)?, None) {
        Link::Account(service, _) | Link::Short(service) => Some(service),
        Link::Page(_) | Link::Elsewhere => None,
    }
}

/// What `text`, a line somebody pasted, says about an account.
pub fn recognise(text: &str) -> Recognised {
    let text = text.trim();
    if let Some(payload) = vietqr::parse(text) {
        return of_code(payload);
    }
    if let Some(url) = links::first_in(text) {
        return match links::read(&url, None) {
            Link::Account(service, identity) => of_account(service, Some(&identity)),
            Link::Short(service) => Recognised {
                url: Some(url.into()),
                problem: Some(NotAnAccount::ShortLink),
                ..of_account(service, None)
            },
            Link::Page(service) => Recognised {
                url: Some(url.into()),
                problem: Some(NotAnAccount::OtherPage),
                ..of_account(service, None)
            },
            Link::Elsewhere => Recognised {
                url: Some(url.into()),
                ..Recognised::default()
            },
        };
    }
    of_line(text)
}

fn of_code(payload: Payload) -> Recognised {
    let problem = payload_problem(&payload);
    let Payload::Transfer(transfer) = payload else {
        return Recognised {
            problem,
            ..Recognised::default()
        };
    };
    let service = services::with_bin(&transfer.bin);
    Recognised {
        service: service.map(|s| s.key.clone()),
        field: Some("bank_account".into()),
        id_kind: Some(IdKind::AccountNumber),
        identifier: Some(transfer.account).filter(|_| problem.is_none()),
        amount: transfer.amount,
        message: transfer.message,
        problem,
        ..Recognised::default()
    }
}

fn of_account(service: &Service, identity: Option<&Identity>) -> Recognised {
    Recognised {
        service: Some(service.key.clone()),
        field: Some(service.category().field.clone()),
        id_kind: identity.map(|i| i.kind),
        identifier: identity.map(|i| i.text.clone()),
        url: identity.and_then(|i| service.address(i)),
        ..Recognised::default()
    }
}

fn of_line(text: &str) -> Recognised {
    let words = words(text);
    if let Some((service, identity)) = named_in(text) {
        let holder = holder_in(&words, service, text);
        return Recognised {
            holder,
            ..of_account(service, identity.as_ref())
        };
    }
    // A service beside a name: "Facebook: Nguyễn Văn An".
    let named = names_in(text, &words, true);
    if let Some(service) = named.first().map(|n| n.service) {
        let shown: Vec<&str> = rest_of(service, text, &words)
            .iter()
            .map(|w| w.text)
            .collect();
        if (2..=8).contains(&shown.len())
            && shown.iter().all(|w| w.chars().all(char::is_alphabetic))
        {
            return Recognised {
                display_name: Some(shown.join(" ")),
                ..of_account(service, None)
            };
        }
    }
    of_bare(text, &words)
}

/// A line without a service: an address of mail, a phone number, a wallet, or an account number
/// that says it is one.
fn of_bare(text: &str, words: &[Word]) -> Recognised {
    let found = |field: &str, id_kind, identifier: &str| Recognised {
        field: Some(field.into()),
        id_kind: Some(id_kind),
        identifier: Some(identifier.into()),
        ..Recognised::default()
    };
    if let [only] = words {
        if let Some(provider) = services::mail_provider(only.text) {
            return Recognised {
                service: Some(provider.key.clone()),
                ..found("email", IdKind::Email, only.text)
            };
        }
        let wallets = services::all().filter(|s| s.id == IdKind::WalletAddress);
        let wallet = wallets
            .filter(|s| s.format.as_ref().is_some_and(|f| f.0.is_match(only.text)))
            .find_map(|s| Some((s, s.identify(only.text)?)));
        if let Some((service, identity)) = wallet {
            return of_account(service, Some(&identity));
        }
        if only
            .text
            .split_once('@')
            .is_some_and(|(name, domain)| !name.is_empty() && domain.contains('.'))
        {
            return found("email", IdKind::Email, only.text);
        }
    }
    let rest: Vec<&Word> = words.iter().filter(|w| !is_label(w)).collect();
    let [number] = &digit_runs(&rest)[..] else {
        return Recognised::default();
    };
    let digits = super::identifiers::phone(number);
    let labels = words
        .iter()
        .filter(|w| is_label(w))
        .map(|w| w.plain.as_str());
    let labels: Vec<&str> = labels.flat_map(|l| l.split(' ')).collect();
    let is_account = ["stk", "tk", "khoan", "account"]
        .iter()
        .any(|l| labels.contains(l));
    if is_account && digits.len() >= 6 {
        let number: String = number.chars().filter(char::is_ascii_digit).collect();
        return Recognised {
            holder: capitals_in(words, |_| false),
            ..found("bank_account", IdKind::AccountNumber, &number)
        };
    }
    if rest.len() == words.len() && text.starts_with('+') || is_mobile(&digits) {
        return found("phone", IdKind::Phone, &digits);
    }
    Recognised::default()
}

/// The holder's name beside an account number: after "chủ tài khoản", or in capitals as banks
/// print it.
fn holder_in(words: &[Word], service: &Service, text: &str) -> Option<String> {
    if service.id != IdKind::AccountNumber && service.id != IdKind::Phone {
        return None;
    }
    let names = names_in(text, words, true);
    let named = |at: usize| {
        names
            .iter()
            .any(|n| (n.first_word..=n.last_word).contains(&at))
    };
    let plain: Vec<&str> = words.iter().map(|w| w.plain.as_str()).collect();
    let said = [&["chu", "tai", "khoan"][..], &["chu", "tk"], &["ctk"]];
    let after = said.iter().find_map(|label| {
        let at = plain.windows(label.len()).position(|w| w == *label)?;
        Some(at + label.len())
    });
    let is_name = |w: &Word| w.text.chars().all(|c| c.is_alphabetic() || c == '\'');
    if let Some(after) = after {
        let name = words.iter().enumerate().skip(after);
        let name = name.take_while(|(at, w)| is_name(w) && !named(*at));
        let name: Vec<&str> = name.map(|(_, w)| w.text).take(8).collect();
        return (name.len() > 1).then(|| name.join(" "));
    }
    capitals_in(words, named)
}

/// The longest run of two or more words in capitals, without the labels before it.
fn capitals_in(words: &[Word], skip: impl Fn(usize) -> bool) -> Option<String> {
    let mut runs: Vec<Vec<&str>> = vec![Vec::new()];
    for (at, word) in words.iter().enumerate() {
        let capitals = word.text.chars().all(|c| c.is_uppercase());
        let label = runs.last().is_some_and(Vec::is_empty) && is_label(word);
        match runs.last_mut() {
            Some(run) if capitals && !label && !skip(at) => run.push(word.text),
            _ => runs.push(Vec::new()),
        }
    }
    let longest = runs.into_iter().max_by_key(Vec::len)?;
    (longest.len() > 1).then(|| longest.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(text: &str) -> (Option<String>, Option<String>, Option<String>) {
        let r = recognise(text);
        (r.service, r.field, r.identifier)
    }

    #[test]
    fn a_service_and_a_value_are_told_apart() {
        for (text, service, field, identifier) in [
            (
                "Vietcombank 0011000012345",
                "vietcombank",
                "bank_account",
                "0011000012345",
            ),
            (
                "Số tài khoản: 0011 0000 12345 tại Ngân hàng TMCP Ngoại thương Việt Nam",
                "vietcombank",
                "bank_account",
                "0011000012345",
            ),
            (
                "TK số: 0900000001 MB Bank",
                "mb_bank",
                "bank_account",
                "0900000001",
            ),
            (
                "STK 19001234567890 TCB NGUYEN VAN AN",
                "techcombank",
                "bank_account",
                "19001234567890",
            ),
            ("zalo 0900.000.001", "zalo", "messaging", "0900000001"),
            ("fb: an.nguyen", "facebook", "social_profile", "an.nguyen"),
            (
                "Instagram @an.nguyen",
                "instagram",
                "social_profile",
                "an.nguyen",
            ),
            (
                "MoMo: +84 900 000 001",
                "momo",
                "bank_account",
                "0900000001",
            ),
            (
                "Mã KH PD10AA0431952 EVN Hà Nội",
                "evn_hanoi",
                "account",
                "PD10AA0431952",
            ),
            (
                "Netflix an@example.com",
                "netflix",
                "account",
                "an@example.com",
            ),
            ("an@gmail.com", "google", "email", "an@gmail.com"),
            (
                "0x52908400098527886E0F7030069857D2E4169EE7",
                "ethereum",
                "bank_account",
                "0x52908400098527886E0F7030069857D2E4169EE7",
            ),
        ] {
            assert_eq!(
                told(text),
                (
                    Some(service.into()),
                    Some(field.into()),
                    Some(identifier.into())
                ),
                "{text}"
            );
        }
    }

    #[test]
    fn a_line_without_a_service_still_says_what_it_can() {
        for (text, field, identifier) in [
            ("0900 000 001", "phone", "0900000001"),
            ("SĐT: 0900.000.001", "phone", "0900000001"),
            ("+1 415 555 0100", "phone", "14155550100"),
            ("an@example.com", "email", "an@example.com"),
            ("STK 0011000012345", "bank_account", "0011000012345"),
        ] {
            let (service, field_told, id) = told(text);
            assert_eq!(service, None, "{text}");
            assert_eq!(
                (field_told.as_deref(), id.as_deref()),
                (Some(field), Some(identifier)),
                "{text}"
            );
        }
        for text in [
            "",
            "Tài khoản có 5 người dùng",
            "0011000012345",
            "Nguyễn Văn An",
            "https://example.com/an",
        ] {
            assert_eq!(told(text), (None, None, None), "{text}");
        }
    }

    #[test]
    fn a_name_beside_a_service_is_the_name_it_shows() {
        let r = recognise("Facebook: Nguyễn Văn An");
        assert_eq!(r.service.as_deref(), Some("facebook"));
        assert_eq!(r.identifier, None);
        assert_eq!(r.display_name.as_deref(), Some("Nguyễn Văn An"));
    }

    #[test]
    fn the_holder_is_read_beside_the_number() {
        for (text, holder) in [
            ("VCB 0011000012345 NGUYEN VAN AN", Some("NGUYEN VAN AN")),
            (
                "SO TAI KHOAN 0011000012345 VCB NGUYEN THI HANG",
                Some("NGUYEN THI HANG"),
            ),
            (
                "Chủ tài khoản: Nguyễn Văn An, Vietcombank 0011000012345",
                Some("Nguyễn Văn An"),
            ),
            ("VCB 0011000012345", None),
        ] {
            assert_eq!(recognise(text).holder.as_deref(), holder, "{text}");
        }
    }

    #[test]
    fn a_payment_code_gives_the_bank_and_the_account() {
        let r = recognise("00020101021238530010A0000007270123000697041601092576788590208QRIBFTTA5303704540410005802VN62150811Chuyen tien6304BBB8");
        assert_eq!(r.service.as_deref(), Some("acb"));
        assert_eq!(r.identifier.as_deref(), Some("257678859"));
        assert_eq!(r.amount.as_deref(), Some("1000"));
        assert_eq!(r.message.as_deref(), Some("Chuyen tien"));
        let broken = recognise("00020101021238530010A000000727");
        assert_eq!(broken.problem, Some(NotAnAccount::MisreadCode));
        let made_up = Payload::Transfer(Transfer {
            bin: "970454".into(),
            account: "99MM24030M12345678".into(),
            amount: None,
            message: None,
        });
        assert!(payable(made_up.clone()).is_err());
        let told = of_code(made_up);
        assert_eq!(told.problem, Some(NotAnAccount::CollectionNumber));
        assert_eq!(told.identifier, None);
    }

    #[test]
    fn short_links_are_kept_and_not_followed() {
        let r = recognise("https://zaloapp.com/qr/p/abc123");
        assert_eq!(r.problem, Some(NotAnAccount::ShortLink));
        assert_eq!(r.service.as_deref(), Some("zalo"));
        assert_eq!(r.url.as_deref(), Some("https://zaloapp.com/qr/p/abc123"));
        let group = recognise("https://www.facebook.com/groups/123456789012");
        assert_eq!(group.problem, Some(NotAnAccount::OtherPage));
        assert_eq!(group.identifier, None);
    }

    #[test]
    fn a_document_names_a_short_bank_only_beside_a_word_for_it() {
        let keys = |text: &str| -> Vec<&str> {
            let named = services_in(text).into_iter();
            named.map(|n| n.service.key.as_str()).collect()
        };
        assert_eq!(keys("mở tại MB, chi nhánh Đống Đa"), ["mb_bank"]);
        assert_eq!(keys("Ngân hàng TMCP Công thương Việt Nam"), ["vietinbank"]);
        assert!(keys("dung lượng 20 mb").is_empty());
        assert!(keys("cần be nhỏ").is_empty());
        assert_eq!(
            keys("Tài khoản Vietcombank và Zalo"),
            ["vietcombank", "zalo"]
        );
    }
}
