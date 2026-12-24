//! Numbers that name one party (ID cards, tax codes, phone numbers), in the form they are
//! compared in, and what can be checked about them.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use chrono::{Datelike, NaiveDate};
use regex::Regex;

use super::catalogue::{Field, FieldShape};

/// Shorter numbers recur by chance and never link a document on their own.
pub const MIN_IDENTIFIER_CHARS: usize = 8;
/// Numbers looked at in one document.
const MAX_NUMBERS: usize = 2000;

/// The form a value is compared in; `None` when plain text comparison is right.
pub fn normalize(field: &Field, value: &str) -> Option<String> {
    let alphanumeric = |v: &str| {
        v.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_uppercase)
            .collect()
    };
    match (field.shape, field.key.as_str()) {
        (FieldShape::Id, _) | (_, "bank_account") => Some(alphanumeric(value)),
        (_, "phone" | "fax") => Some(phone(value)),
        (_, "email") => Some(value.trim().to_lowercase()),
        _ => None,
    }
}

/// A phone number's digits, Vietnamese numbers starting with 0.
pub fn phone(value: &str) -> String {
    let digits: String = value.chars().filter(char::is_ascii_digit).collect();
    let national = digits
        .strip_prefix("0084")
        .or_else(|| digits.strip_prefix("84").filter(|rest| rest.len() >= 9));
    match national {
        Some(rest) => format!("0{}", rest.trim_start_matches('0')),
        None => digits,
    }
}

/// Every number and code in `text` long enough to name a party, as [`normalize`] writes them.
pub fn numbers_in(text: &str) -> Vec<String> {
    // Digits in groups ("0100 109 106-001"), and codes mixing letters and digits.
    static DIGITS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\+?\d(?:[ .\-]?\d){7,18}").expect("valid regex"));
    static CODE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\b[0-9A-Za-z]{8,20}\b").expect("valid regex"));
    let mut found = BTreeSet::new();
    for m in DIGITS.find_iter(text) {
        found.insert(phone(m.as_str()));
        found.insert(m.as_str().chars().filter(char::is_ascii_digit).collect());
        // Neighbouring numbers run together when only a space parts them.
        for part in m.as_str().split(' ') {
            found.insert(part.chars().filter(char::is_ascii_digit).collect());
        }
    }
    for m in CODE.find_iter(text) {
        if m.as_str().bytes().any(|b| b.is_ascii_digit()) {
            found.insert(m.as_str().to_uppercase());
        }
    }
    found
        .into_iter()
        .filter(|n| n.len() >= MIN_IDENTIFIER_CHARS)
        .take(MAX_NUMBERS)
        .collect()
}

/// Whether `code` can be a Vietnamese tax code: ten digits of which the last checks the others,
/// and three more for a dependent unit.
pub fn is_tax_code(code: &str) -> bool {
    const WEIGHTS: [u32; 9] = [31, 29, 23, 19, 17, 13, 7, 5, 3];
    let digits: Option<Vec<u32>> = code.chars().map(|c| c.to_digit(10)).collect();
    let Some(digits) = digits.filter(|d| d.len() == 10 || d.len() == 13) else {
        return false;
    };
    let sum: u32 = WEIGHTS.iter().zip(&digits).map(|(w, d)| w * d).sum();
    10 - sum % 11 == digits[9]
}

/// What is odd about a personal ID number, given what else is known of its holder: OCR often
/// misreads one digit of twelve. The first six digits hold the province of registration, the
/// sex and century, and the year of birth. The answer is a code: id_length, id_birth_year, id_sex.
pub fn personal_id_problem(
    number: &str,
    born: Option<NaiveDate>,
    female: Option<bool>,
) -> Option<&'static str> {
    let digits: Vec<i32> = number
        .chars()
        .filter_map(|c| c.to_digit(10))
        .map(|d| d as i32)
        .collect();
    if digits.len() != 12 || number.chars().count() != 12 {
        return Some("id_length");
    }
    let year = 1900 + digits[3] / 2 * 100 + digits[4] * 10 + digits[5];
    if born.is_some_and(|b| b.year() != year) {
        return Some("id_birth_year");
    }
    if female.is_some_and(|f| f != (digits[3] % 2 == 1)) {
        return Some("id_sex");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parties::catalogue::{field, PartyKind};

    #[test]
    fn values_are_compared_in_one_form() {
        let norm = |kind, key, value| normalize(field(kind, key).unwrap(), value);
        let person = |key, value| norm(PartyKind::Person, key, value);
        assert_eq!(
            person("id.passport", "b 123-4567").as_deref(),
            Some("B1234567")
        );
        for number in ["0912 345 678", "+84 912.345.678", "0084912345678"] {
            assert_eq!(person("phone", number).as_deref(), Some("0912345678"));
        }
        assert_eq!(
            person("email", " An@Example.COM ").as_deref(),
            Some("an@example.com")
        );
        assert_eq!(person("occupation", "Kỹ sư"), None);
    }

    #[test]
    fn numbers_are_found_however_they_are_spaced() {
        let found = numbers_in(
            "MST: 0100109106-001. CCCD 001 048 000 123 cấp 2021, ĐT +84 912 345 678, hộ chiếu B1234567, số 1234567",
        );
        for wanted in ["0100109106001", "001048000123", "0912345678", "B1234567"] {
            assert!(
                found.iter().any(|n| n == wanted),
                "{wanted} not in {found:?}"
            );
        }
        assert!(!found.iter().any(|n| n == "1234567"));
    }

    #[test]
    fn a_tax_code_checks_itself() {
        assert!(is_tax_code("0100109106")); // Viettel
        assert!(is_tax_code("0100109106001"));
        assert!(!is_tax_code("0100109107"));
        assert!(!is_tax_code("010010910"));
        assert!(!is_tax_code("01001O9106"));
    }

    #[test]
    fn a_personal_id_agrees_with_its_holder() {
        let born = NaiveDate::from_ymd_opt(1985, 5, 2);
        assert_eq!(personal_id_problem("001085000123", born, Some(false)), None);
        assert_eq!(personal_id_problem("001185000123", born, Some(true)), None);
        assert!(personal_id_problem("001086000123", born, None).is_some());
        assert!(personal_id_problem("001085000123", born, Some(true)).is_some());
        assert!(personal_id_problem("00108500012", None, None).is_some());
        assert_eq!(
            personal_id_problem(
                "079204000123",
                NaiveDate::from_ymd_opt(2004, 1, 1),
                Some(false)
            ),
            None
        );
    }
}
