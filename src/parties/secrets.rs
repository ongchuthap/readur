//! Finds passwords and other keys in what is about to be recorded. They belong in a password
//! manager: this database, its backups, its search and its exports hold plain text.

use std::fmt;
use std::sync::LazyLock;

use regex::Regex;
use unicode_normalization::UnicodeNormalization;

use super::dates;
use crate::utils::accents::folded;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Secret {
    Password,
    Pin,
    OneTimeCode,
    /// The seed that one-time codes are made from.
    CodeSeed,
    RecoveryCode,
    RecoveryPhrase,
    PrivateKey,
    CardNumber,
    /// The three or four digits on the back of a card.
    CardCode,
}

impl fmt::Display for Secret {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Self::Password => "a password",
            Self::Pin => "a PIN",
            Self::OneTimeCode => "a one-time code",
            Self::CodeSeed => "the key of an authenticator app",
            Self::RecoveryCode => "a recovery code",
            Self::RecoveryPhrase => "a recovery phrase",
            Self::PrivateKey => "a private key",
            Self::CardNumber => "a full card number",
            Self::CardCode => "a card's security code",
        })
    }
}

/// A text, and the same without accents in lower-case ASCII, character for character: an index in
/// one is an index in the other.
struct Text {
    said: Vec<char>,
    plain: String,
}

impl Text {
    fn new(text: &str) -> Self {
        let said: Vec<char> = text.nfc().collect();
        let plain = said
            .iter()
            .map(|c| match folded(*c).next() {
                Some(c) if c.is_ascii() => c,
                // A letter of another alphabet still joins the word it is in
                Some(c) if c.is_alphabetic() => 'z',
                _ => ' ',
            })
            .collect();
        Self { said, plain }
    }

    fn original(&self, range: std::ops::Range<usize>) -> String {
        self.said[range].iter().collect()
    }
}

/// The secret `text` holds, if any. Text that only speaks of one ("changed the password on 1/3")
/// holds none.
pub fn find(text: &str) -> Option<Secret> {
    let text = Text::new(text);
    let checks: [(Secret, fn(&Text) -> bool); 9] = [
        (Secret::PrivateKey, has_private_key),
        (Secret::CodeSeed, has_code_seed),
        (Secret::RecoveryPhrase, has_recovery_phrase),
        (Secret::CardNumber, |t| has_card_number(&t.plain)),
        (Secret::CardCode, has_card_code),
        (Secret::Password, has_password),
        (Secret::Pin, has_pin),
        (Secret::OneTimeCode, has_one_time_code),
        (Secret::RecoveryCode, has_recovery_code),
    ];
    checks
        .into_iter()
        .find_map(|(secret, held)| held(&text).then_some(secret))
}

/// Defines a function returning a pattern compiled once.
macro_rules! pattern {
    ($name:ident, $pattern:expr) => {
        fn $name() -> &'static Regex {
            static PATTERN: LazyLock<Regex> =
                LazyLock::new(|| Regex::new($pattern).expect("valid pattern"));
            &PATTERN
        }
    };
}

/// Words after "password" that make the rest be about it: who keeps it, when it changed.
const ABOUT: [&str; 22] = [
    "manager", "quan ly", "doi", "changed", "change", "reset", "expire", "het han", "cap nhat",
    "updated", "goi y", "hint", "noi cat", "cat o", "luu o", "stored", "kept", "policy", "quen",
    "forgot", "lan cuoi", "lost",
];
/// Where passwords are kept, and other single words that answer "password:" without being one.
const NOT_A_PASSWORD: [&str; 36] = [
    "1password",
    "bitwarden",
    "vaultwarden",
    "keepass",
    "keepassxc",
    "lastpass",
    "dashlane",
    "keychain",
    "icloud",
    "nordpass",
    "enpass",
    "proton",
    "roboform",
    "google",
    "chrome",
    "none",
    "unknown",
    "known",
    "khong",
    "chua",
    "quen",
    "forgotten",
    "changed",
    "same",
    "default",
    "yes",
    "co",
    "roi",
    "ask",
    "hoi",
    "empty",
    "paper",
    "required",
    "protected",
    "secret",
    "hidden",
];

/// Passes that are tickets.
const TICKETS: [&str; 9] = [
    "boarding", "season", "day", "bus", "gym", "travel", "annual", "monthly", "visitor",
];
const AROUND_A_WORD: [char; 9] = ['.', ',', ';', ')', '(', '"', '\'', '“', '”'];

fn has_password(text: &Text) -> bool {
    pattern!(
        with_separator,
        r"\b(?:mat khau|mat ma|mk|pass ?word|passwd|passcode|passphrase|pwd|pass)\b(?P<about>[^:=\n]{0,40}?)(?:(?P<mark>[:=])|\b(?:la|is)\b)[ \t]*(?P<word>\S+)(?P<rest>[^\n]*)"
    );
    pattern!(
        side_by_side,
        r"\b(?:mat khau|mat ma|mk|pass ?word|passwd|passcode|passphrase|pwd|pass)\s+(?P<word>\S+)"
    );
    let is_about = |words: &str| ABOUT.iter().any(|a| words.contains(a));
    let separated = with_separator().captures_iter(&text.plain).any(|found| {
        let before = &text.plain[..found.get(0).map_or(0, |m| m.start())];
        let word = found.name("word").map(|m| m.range()).unwrap_or_default();
        let alone = found["rest"].trim().is_empty();
        let marked = found.name("mark").is_some();
        !is_about(&found["about"])
            && !["goi y", "hint"]
                .iter()
                .any(|w| before.trim_end().ends_with(w))
            && is_password(&text.original(word), marked && alone)
    });
    separated
        || side_by_side().captures_iter(&text.plain).any(|found| {
            let word = found.name("word").map(|m| m.range()).unwrap_or_default();
            let word = text.original(word);
            let word = word.trim_matches(AROUND_A_WORD);
            let before = &text.plain[..found.get(0).map_or(0, |m| m.start())];
            if TICKETS.iter().any(|kind| before.trim_end().ends_with(kind)) {
                return false;
            }
            let mixed = word.contains(|c: char| c.is_ascii_digit())
                && word.contains(|c: char| c.is_ascii_alphabetic());
            mixed && word.chars().count() >= 6 && is_password(word, false)
        })
}

/// Whether the word after "password:" is one. A word of letters is only when it stands `alone`:
/// more words are a sentence.
fn is_password(word: &str, alone: bool) -> bool {
    let word = word.trim_matches(AROUND_A_WORD);
    let lower = word.to_lowercase();
    let ordinary = word.chars().count() < 4
        || !word.contains(char::is_alphanumeric)
        || NOT_A_PASSWORD
            .iter()
            .any(|known| lower.starts_with(known) || lower.ends_with(known))
        || lower.starts_with("http")
        || (word.contains('@') && word.rsplit('@').next().is_some_and(|d| d.contains('.')))
        || is_date(word);
    if ordinary {
        return false;
    }
    let digits = word.chars().filter(char::is_ascii_digit).count();
    let inner_symbol = word.contains(|c: char| "!@#$%^&*_+=~?<>|\\".contains(c));
    digits > 0 && word.is_ascii() || inner_symbol || alone && word.is_ascii()
}

fn is_date(word: &str) -> bool {
    let year = word.parse().is_ok_and(|year| (1900..=2100).contains(&year));
    let parted = word.contains(['/', '.', '-'])
        && word
            .chars()
            .all(|c| c.is_ascii_digit() || "/.-".contains(c));
    year || parted && dates::span(word).min.is_some()
}

/// Words between the name of a code and a number that make it a date, a sender or a period.
fn is_other_number(between: &str, number: &str, after: &str) -> bool {
    let telling = [
        "nam", "ngay", "thang", "tu", "from", "since", "in", "on", "year", "doi", "changed",
        "dau so", "tong dai", "ve", "toi", "to", "via", "gui", "den", "until",
    ];
    let words: Vec<&str> = between.split_whitespace().collect();
    let told = telling.iter().any(|t| {
        words
            .windows(t.split(' ').count())
            .any(|w| w.join(" ") == *t)
    });
    // More digits after a space or a dot: a phone number or a date
    let goes_on = after
        .strip_prefix([' ', '.', '-', '/'])
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
    told || goes_on || number.is_empty()
}

/// Whether one of `pattern`'s matches has a number that is the code itself.
fn has_code(text: &Text, pattern: &Regex, fits: fn(&str) -> bool) -> bool {
    pattern.captures_iter(&text.plain).any(|found| {
        let part = |name| found.name(name).map_or("", |m| m.as_str());
        let end = found.get(0).map_or(0, |m| m.end());
        fits(part("code")) && !is_other_number(part("between"), part("code"), &text.plain[end..])
    })
}

fn has_pin(text: &Text) -> bool {
    pattern!(
        pin,
        r"\b(?:ma pin|pin code|pin number|(?P<bare>pin))\b(?P<between>[^0-9\n]{0,40}?)\b(?P<code>\d{4,8})\b"
    );
    pin().captures_iter(&text.plain).any(|found| {
        // "Pin" is a battery in Vietnamese
        let capitals = found
            .name("bare")
            .is_none_or(|m| text.original(m.range()) == "PIN");
        let end = found.get(0).map_or(0, |m| m.end());
        capitals && !is_other_number(&found["between"], &found["code"], &text.plain[end..])
    })
}

fn has_card_code(text: &Text) -> bool {
    pattern!(
        code,
        r"\b(?:cvv2?|cvc2?|csc)\b(?P<between>[^0-9\n]{0,15}?)\b(?P<code>\d{3,4})\b"
    );
    has_code(text, code(), |_| true)
}

fn has_one_time_code(text: &Text) -> bool {
    pattern!(
        code,
        r"\b(?:otp|ma xac (?:thuc|minh|nhan)|verification code|one.time (?:password|code)|2fa code)\b(?P<between>[^0-9\n]{0,30}?)\b(?P<code>\d{4,8})\b"
    );
    has_code(text, code(), |_| true)
}

fn has_recovery_code(text: &Text) -> bool {
    pattern!(
        code,
        r"\b(?:ma (?:du phong|khoi phuc)|(?:recovery|backup) codes?)\b(?P<between>[^0-9\n]{0,20}?)(?P<code>\b[a-z0-9]{3,}(?:-[a-z0-9]{3,})*)\b"
    );
    has_code(text, code(), |code| {
        let digits = code.chars().filter(char::is_ascii_digit).count();
        code.len() >= 6 && digits > 0 && !(code.len() >= 9 && digits == code.len())
    })
}

fn has_code_seed(text: &Text) -> bool {
    pattern!(
        seed,
        r"\b(?:secret|seed|setup key|otp key|khoa otp|khoa bi mat|khoa thiet lap|2fa|authenticator)\b[^\n]{0,30}?\b(?P<seed>(?:[a-z2-7]{4} ){3,15}[a-z2-7]{4}|[a-z2-7]{16,64})\b"
    );
    text.plain.contains("otpauth://")
        || seed().captures_iter(&text.plain).any(|found| {
            let seed = found.name("seed").map(|m| m.range()).unwrap_or_default();
            let seed = text.original(seed);
            // Ordinary words are in neither
            seed.contains(|c: char| c.is_ascii_digit())
                || seed.chars().all(|c| c.is_ascii_uppercase() || c == ' ')
        })
}

fn has_private_key(text: &Text) -> bool {
    pattern!(
        written,
        r"-----BEGIN [A-Z ]*PRIVATE KEY|\b[xyz]prv[0-9A-Za-z]{90,}|\b(?:5[1-9A-HJ-NP-Za-km-z]{50}|[KL][1-9A-HJ-NP-Za-km-z]{51})\b"
    );
    pattern!(
        named,
        r"\b(?:private key|khoa rieng)\b[^\n]{0,30}?\b(?:0x)?[0-9a-f]{64}\b"
    );
    written().is_match(&text.original(0..text.said.len())) || named().is_match(&text.plain)
}

/// Twelve or more words in a row like the ones wallets give, or half as many after their name.
fn has_recovery_phrase(text: &Text) -> bool {
    pattern!(
        named,
        r"\b(?:seed|recovery|backup|secret|mnemonic) (?:phrase|words?)\b|\bcum tu khoi phuc\b|\bmnemonic\b"
    );
    const PHRASE: usize = 12;
    let longest = |plain: &str, said: &str| {
        let words = plain.split_whitespace().zip(said.split_whitespace());
        let mut runs = vec![0];
        for (plain, said) in words {
            if is_seed_word(plain, said) {
                *runs.last_mut().unwrap_or(&mut 0) += 1;
            } else if !is_numbering(plain) {
                runs.push(0);
            }
        }
        runs.into_iter().max().unwrap_or_default()
    };
    let after_name = named().find(&text.plain).map_or(0, |name| {
        let said = text.original(name.end()..text.said.len());
        longest(&text.plain[name.end()..], &said)
    });
    let said = text.original(0..text.said.len());
    after_name >= PHRASE / 2 || longest(&text.plain, &said) >= PHRASE
}

/// "1." or "12)" before a word of a phrase.
fn is_numbering(word: &str) -> bool {
    let digits = word.trim_end_matches(['.', ')', ':']);
    !digits.is_empty() && digits.len() <= 2 && digits.bytes().all(|b| b.is_ascii_digit())
}

/// Whether a word can be of a recovery phrase: three to eight unaccented small letters, and not
/// one of the words that hold sentences together, which no phrase has.
fn is_seed_word(plain: &str, said: &str) -> bool {
    const JOINING: [&str; 48] = [
        "the", "and", "for", "with", "that", "are", "was", "were", "has", "have", "from", "they",
        "his", "her", "she", "him", "our", "your", "their", "its", "not", "but", "you", "who",
        "had", "been", "would", "could", "should", "those", "these", "than", "them", "very", "cua",
        "cho", "voi", "khong", "nguoi", "trong", "ngoai", "duoc", "nhung", "chua", "den", "ong",
        "anh", "nha",
    ];
    let word = plain.trim_end_matches(',');
    (3..=8).contains(&word.len())
        && word.bytes().all(|b| b.is_ascii_lowercase())
        && said.trim_end_matches(',') == word
        && !JOINING.contains(&word)
}

/// Sixteen digits, or as many as the issuer uses, that begin like a card and check themselves.
/// They may stand in groups.
fn has_card_number(plain: &str) -> bool {
    pattern!(run, r"\d+(?:[ .\-]\d+)*");
    run().find_iter(plain).any(|run| {
        let groups: Vec<&str> = run.as_str().split([' ', '.', '-']).collect();
        (0..groups.len()).any(|from| {
            let mut digits = String::new();
            groups[from..].iter().any(|group| {
                digits.push_str(group);
                is_card(&digits)
            })
        })
    })
}

fn is_card(digits: &str) -> bool {
    let start = |length: usize| digits.get(..length).and_then(|s| s.parse::<u32>().ok());
    let begins = |length, range: std::ops::RangeInclusive<u32>| {
        start(length).is_some_and(|start| range.contains(&start))
    };
    let known = match digits.len() {
        15 => begins(2, 34..=34) || begins(2, 37..=37),
        16 => {
            begins(1, 4..=4)
                || begins(2, 51..=55)
                || begins(4, 2221..=2720)
                || begins(4, 3528..=3589)
                || begins(2, 62..=62)
                || begins(4, 9704..=9704)
        }
        19 => begins(4, 9704..=9704),
        _ => false,
    };
    let sum: u32 = digits
        .bytes()
        .rev()
        .map(|b| u32::from(b - b'0'))
        .enumerate()
        .map(|(at, d)| match (at % 2, d) {
            (0, d) => d,
            (_, d) if d > 4 => d * 2 - 9,
            (_, d) => d * 2,
        })
        .sum();
    known && sum % 10 == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_found_however_they_are_written() {
        for (text, secret) in [
            ("mật khẩu: abc12345", Secret::Password),
            ("Mật khẩu Zalo của mẹ là Hoa2019", Secret::Password),
            ("MK: hoahong", Secret::Password),
            ("mk Abc@12345", Secret::Password),
            ("đăng nhập an.nguyen / pass Abc12345", Secret::Password),
            ("password = hunter-two!", Secret::Password),
            ("Password (wifi): 0900000001", Secret::Password),
            ("password is s3cret", Secret::Password),
            ("mật khẩu: 1234", Secret::Password),
            ("PIN: 1234", Secret::Pin),
            ("mã PIN thẻ VCB là 123456", Secret::Pin),
            ("PIN code 482913", Secret::Pin),
            ("mã OTP 482913", Secret::OneTimeCode),
            ("verification code: 4829", Secret::OneTimeCode),
            ("CVV 123", Secret::CardCode),
            ("otpauth://totp/An?secret=ABC", Secret::CodeSeed),
            ("setup key: jbsw y3dp ehpk 3pxp", Secret::CodeSeed),
            ("2FA secret JBSWYDPEHPKPXPAA", Secret::CodeSeed),
            ("mã khôi phục: 8f3k-29dk", Secret::RecoveryCode),
            ("backup codes 12345678", Secret::RecoveryCode),
            (
                "abandon ability able about above absent absorb abstract absurd abuse access accident",
                Secret::RecoveryPhrase,
            ),
            (
                "1. legal 2. winner 3. thank 4. year 5. wave 6. sausage 7. worth 8. useful 9. legal 10. winner 11. thank 12. yellow",
                Secret::RecoveryPhrase,
            ),
            (
                "seed phrase: legal winner thank year wave sausage",
                Secret::RecoveryPhrase,
            ),
            ("-----BEGIN OPENSSH PRIVATE KEY-----", Secret::PrivateKey),
            (
                "5HueCGU8rMjxEXxiPuD5BDku4MkFqeZyd4dZ1jvhTVqvbTLvyTJ",
                Secret::PrivateKey,
            ),
            (
                "khoá riêng: e9873d79c6d87dc0fb6a5778633389f4453213303da61f20bd67fc233aa33262",
                Secret::PrivateKey,
            ),
            ("4111 1111 1111 1111", Secret::CardNumber),
            ("thẻ 5555-5555-5555-4444 hết hạn 12/28", Secret::CardNumber),
            ("số thẻ 378282246310005", Secret::CardNumber),
            ("9704000000000018", Secret::CardNumber),
        ] {
            assert_eq!(find(text), Some(secret), "{text}");
        }
    }

    #[test]
    fn talk_about_secrets_is_not_one() {
        for text in [
            "",
            "Quên mật khẩu, nhờ con đổi hộ",
            "Đổi mật khẩu ngày 12/3/2024",
            "mật khẩu đổi lần cuối: 12/3/2024",
            "Mật khẩu: cất trong KeePass, mục Gia đình",
            "Mật khẩu: KeePass",
            "password: 1Password",
            "Password manager: Bitwarden",
            "KeePass: Gia đình › Zalo mẹ",
            "1Password: Family/Zalo",
            "Mật khẩu là ngày sinh của con",
            "mật khẩu gồm 8 ký tự",
            "mật khẩu: ****",
            "gợi ý mật khẩu: tên con mèo",
            "The password is kept by the eldest son",
            "Xác thực 2 lớp qua SMS",
            "Đổi mã PIN năm 2024",
            "Thay pin điện thoại 2024",
            "Pin 5000 mAh",
            "Mã PIN gồm 6 số",
            "OTP gửi về 0900 000 001",
            "OTP gửi về số 0900000001",
            "Mã OTP gửi từ đầu số 8079",
            "mã khôi phục gửi qua SIM của mẹ",
            "boarding pass VN1234, ghế 12A",
            "season pass 2024",
            "Passport B1234567",
            "Compass Travel 12345",
            "0011000012345",
            "9001 0012 3456 7890",
            "4111 1111 1111 1112",
            "IMEI 490154203237518",
            "8934 5678 9012 3",
            "Mã số thuế 0100109106-001, điện thoại 024 3825 4321",
            "https://example.com/reset-password?id=42",
            "secretary of the cooperative from 1985 to 1990",
            "Ông An sinh ra và lớn lên ở làng, học trường làng rồi đi bộ đội, sau về dạy học ở xã nhà",
            "ong an sinh ra va lon len o lang hoc truong lang roi di bo doi sau ve day hoc o xa",
            "He taught maths at the village school for thirty years and then kept bees with his wife",
            "0x52908400098527886E0F7030069857D2E4169EE7",
            "bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq",
        ] {
            assert_eq!(find(text), None, "{text}");
        }
    }
}
