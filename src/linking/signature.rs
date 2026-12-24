//! Who signed a paper: the name at its foot, under the office in capitals and beside the list of
//! those who get a copy.

use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use super::letterhead::{capitalised, capitals, regex, trimmed, Named};
use super::persons::{is_common_family_name, is_family_name, is_syllable};
use super::text::{norm, Text};

/// Lines from "Nơi nhận" to the signature beside or below it.
const FOOT_LINES: usize = 45;

/// Who signs, in capitals above the name.
static POWER: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?:^|[^a-z])(?:(?:tm|kt|tl|tuq|q)\s?[.,]\s?[a-z]|(?:thu tuong|bo truong|thu truong|chu tich|chu nhiem|giam doc|thong doc|cuc truong|vu truong|chanh van phong|hieu truong|truong phong|chanh an|vien truong|vien chu tich|tong bien tap|truong ban|tong thu ky|tong thanh tra|tu lenh|tong kiem toan|bi thu|truong doan|tham phan|nguoi ky)(?:$|[^a-z]))",
    )
});
static RECIPIENTS: LazyLock<Regex> = LazyLock::new(|| regex(r"noi nha[nm]\s*[:;]?"));
static RANK: LazyLock<Regex> = LazyLock::new(|| {
    regex(r"^(?:(?:gs|pgs|ts|ths|bs|ks|ls|dr)\.\s?|(?:dai|thuong|trung|thieu) (?:tuong|ta|uy) )+")
});
/// Who is named in a list of recipients, not under it.
static RECIPIENT: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?:^|[^a-z])(?:pcn|btcn|ttg|p?ttg|pttgtt|tbt|ctn|ong|ba|dc|dong chi|thu tuong|chu tich|bo truong|cac|vu|cuc)\s*:?\s*$",
    )
});

/// Family names with their accents, for one whose first letters are under the stamp.
const FAMILY: [&str; 16] = [
    "nguyễn", "trần", "lê", "phạm", "hoàng", "huỳnh", "phan", "vũ", "võ", "đặng", "bùi", "đỗ",
    "hồ", "ngô", "dương", "trương",
];

/// The family name a word is the end of: "guyễn" is "Nguyễn".
fn mended(word: &str) -> Option<String> {
    let word = word.to_lowercase();
    if word.chars().count() < 2 {
        return None;
    }
    let mut whole = FAMILY
        .iter()
        .filter(|name| name.ends_with(&word) && **name != word);
    match (whole.next(), whole.next()) {
        (Some(name), None) => Some(capitalised(name)),
        _ => None,
    }
}

/// `words` as somebody's full name, written with capitals at the start of each word.
fn full_name(words: &[&str]) -> Option<String> {
    let well_written = |w: &&str| {
        let mut chars = w.chars();
        chars.next().is_some_and(char::is_uppercase)
            && chars.all(char::is_lowercase)
            && is_syllable(&norm(w))
    };
    let (first, rest) = words.split_first()?;
    // A stroke of the signature read as a letter: "mTô".
    let first = &first
        .trim_start_matches(|c: char| c.is_ascii_lowercase() && first.contains(char::is_uppercase));
    if !(1..=4).contains(&rest.len()) || !rest.iter().all(well_written) {
        return None;
    }
    let family = if well_written(first) && is_family_name(&norm(first)) {
        (*first).to_string()
    } else {
        mended(first).filter(|_| rest.len() >= 2)?
    };
    Some(format!("{family} {}", rest.join(" ")))
}

/// A name that is all of a line.
fn name_alone(text: &Text, line: &Range<usize>) -> Option<Named> {
    let starts_a_list = text.plain[line.clone()]
        .trim_start()
        .starts_with(['-', '*', '+']);
    let mut span = trimmed(text, line.clone());
    let ends_open = text.plain[span.end..line.end].contains([',', ';', ':']);
    if let Some(rank) = RANK.find(&text.plain[span.clone()]) {
        span.start += rank.end();
    }
    let printed = text.words(span.start, span.end);
    let words: Vec<&str> = printed.split(' ').collect();
    let name = full_name(&words).filter(|_| !starts_a_list)?;
    let office = POWER.is_match(&text.plain[span.clone()]);
    (!office && !ends_open).then_some(Named { name, span })
}

/// A name at the end of a line of the other column: "- Các đoàn thể; Bùi Thanh Sơn".
fn name_beside(text: &Text, line: &Range<usize>) -> Option<Named> {
    let span = trimmed(text, line.clone());
    let ends_open = text.plain[span.end..line.end].contains([',', ';', ':']);
    let plain = &text.plain[span.clone()];
    let starts: Vec<usize> = plain
        .rmatch_indices(' ')
        .map(|(i, _)| span.start + i + 1)
        .take(5)
        .collect();
    let named = starts.iter().rev().find_map(|start| {
        let printed = text.words(*start, span.end);
        let words: Vec<&str> = printed.split(' ').collect();
        let family = norm(words[0]);
        let sure =
            is_common_family_name(&family) || mended(words[0]).is_some() || is_family_name(&family);
        let name = full_name(&words).filter(|_| sure && words.len() >= 3)?;
        let before = &text.plain[span.start..*start];
        (!RECIPIENT.is_match(before) && !before.trim_end().ends_with(',')).then_some(Named {
            name,
            span: *start..span.end,
        })
    });
    named.filter(|_| !ends_open)
}

/// Who signed: the name under an office in capitals, at the foot of the paper itself and not of
/// what is attached to it.
pub(super) fn signer(text: &Text, lines: &[Range<usize>], body: usize) -> Option<Named> {
    let recipients =
        (body..lines.len()).find(|i| RECIPIENTS.is_match(&text.plain[lines[*i].clone()]));
    match recipients {
        Some(at) => signer_near(text, lines, body, at),
        None => signer_at_the_end(text, lines, body),
    }
}

/// The last name with a line of its own under one in capitals. Under a contract it would be one
/// of two.
fn signer_at_the_end(text: &Text, lines: &[Range<usize>], body: usize) -> Option<Named> {
    static PARTY: LazyLock<Regex> = LazyLock::new(|| regex(r"\bben\b|khach hang|nguoi"));
    (body.max(1)..lines.len()).rev().find_map(|i| {
        let above = &lines[i - 1];
        let plain = &text.plain[above.clone()];
        let office = capitals(text, above)
            && plain.bytes().filter(u8::is_ascii_alphabetic).count() >= 6
            && !PARTY.is_match(plain);
        name_alone(text, &lines[i]).filter(|_| office)
    })
}

/// The signature stands beside or under the list of those who get a copy.
fn signer_near(
    text: &Text,
    lines: &[Range<usize>],
    body: usize,
    recipients: usize,
) -> Option<Named> {
    let plain = |i: usize| &text.plain[lines[i].clone()];
    let power = |i: &usize| {
        let found = POWER.find(plain(*i));
        found.is_some_and(|m| {
            let at = lines[*i].start;
            capitals(text, &(at + m.start()..at + m.end()))
        })
    };
    let from = recipients.saturating_sub(6).max(body);
    let until = (recipients + FOOT_LINES).min(lines.len());
    let page = (recipients..until).find(|i| plain(*i).contains("--- page break"));
    let until = page.unwrap_or(until);
    let start = (from..until).find(power).unwrap_or(recipients);
    let under = || start + 1..until;
    under()
        .find_map(|i| name_alone(text, &lines[i]))
        .or_else(|| (start..until).find_map(|i| name_beside(text, &lines[i])))
}
