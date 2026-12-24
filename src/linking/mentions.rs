//! Where names stand in a text, to turn them into links.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;
use uuid::Uuid;

use super::directory::{Directory, KnownName};
use super::persons;
use super::reader::MAX_CHARS;
use super::text::{norm, Text};
use crate::parties::catalogue::PartyKind;

/// Words around a name shown with it.
const QUOTE_CHARS: usize = 200;

/// A place of the name with this index, in UTF-16 units.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spoken {
    pub name: usize,
    pub span: Range<i32>,
}

/// "anh Tuấn": a form of address with a given name.
static ADDRESSED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:anh|chi|ong|ba|co|chu|bac|em|chau|thay|cau|di|mo|thim|cu) ([a-z]+)\b")
        .expect("a valid pattern")
});

/// Every place where one of `names` stands, in order. Somebody addressed by the given name alone
/// is found where only one person of the list has it.
pub fn spoken(raw: &str, names: &[(PartyKind, &str)]) -> Vec<Spoken> {
    let cut = raw.char_indices().nth(MAX_CHARS).map_or(raw.len(), |c| c.0);
    let text = Text::new(&raw[..cut]);
    let mut index: HashMap<(PartyKind, String), usize> = HashMap::new();
    let mut given: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, (kind, name)) in names.iter().enumerate() {
        let plain = norm(name);
        if let (PartyKind::Person, Some((_, last))) = (kind, plain.rsplit_once(' ')) {
            given.entry(last.to_string()).or_default().push(i);
        }
        index.entry((*kind, plain)).or_insert(i);
    }
    let known = names.iter().map(|(kind, name)| KnownName {
        party: Uuid::nil(),
        kind: *kind,
        name: name.to_string(),
    });
    let mut found: Vec<(usize, Range<usize>)> = Directory::new(known.collect())
        .find(&text)
        .into_iter()
        .filter(|(kind, span)| *kind != PartyKind::Person || !persons::is_place(&text, span))
        .filter_map(|(kind, span)| {
            let plain = norm(text.slice(span.start, span.end));
            Some((*index.get(&(kind, plain))?, span))
        })
        .collect();
    for address in ADDRESSED.captures_iter(&text.plain) {
        let Some(word) = address.get(1) else { continue };
        let span = word.start()..word.end();
        let alone = {
            let after = &text.plain[span.end..];
            let next = after.strip_prefix(' ').and_then(|a| a.chars().next());
            !(next.is_some_and(char::is_alphabetic) && text.upper(span.end + 1))
        };
        let taken = found
            .iter()
            .any(|(_, f)| f.start < span.end && span.start < f.end);
        if let Some([one]) = given.get(word.as_str()).map(Vec::as_slice) {
            if alone && !taken && text.upper(span.start) {
                found.push((*one, span));
            }
        }
    }
    found.sort_by_key(|(_, span)| span.start);
    found
        .into_iter()
        .map(|(name, span)| Spoken {
            name,
            span: text.utf16(span.start)..text.utf16(span.end),
        })
        .collect()
}

/// The words around the first place where one of `names` stands.
pub fn quoted(raw: &str, names: &[(PartyKind, &str)]) -> Option<String> {
    let first = spoken(raw, names).into_iter().next()?;
    let text = Text::new(raw);
    let (start, end) = (text.unit_at(first.span.start), text.unit_at(first.span.end));
    let (a, b) = text.quote(start, end, QUOTE_CHARS);
    Some(text.words(a, b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use PartyKind::{Organization, Person};

    /// The words at the spans, cut the way JavaScript cuts.
    fn cut(raw: &str, names: &[(PartyKind, &str)]) -> Vec<(usize, String)> {
        let units: Vec<u16> = raw.encode_utf16().collect();
        spoken(raw, names)
            .iter()
            .map(|s| {
                let span = s.span.start as usize..s.span.end as usize;
                (s.name, String::from_utf16(&units[span]).unwrap())
            })
            .collect()
    }

    #[test]
    fn names_are_found_where_javascript_counts() {
        let names = [(Person, "Lê Minh Tuấn"), (Organization, "Công ty Hoà Phát")];
        let raw = "🌸 Ông LÊ MINH TUẤN làm ở Công ty Hòa Phát. Anh Tuấn nghỉ hôm nay.";
        let found = cut(raw, &names);
        let expected = [(0, "LÊ MINH TUẤN"), (1, "Công ty Hòa Phát"), (0, "Tuấn")];
        let expected: Vec<(usize, String)> =
            expected.iter().map(|(i, s)| (*i, s.to_string())).collect();
        assert_eq!(found, expected);
    }

    #[test]
    fn a_given_name_of_two_is_nobodys() {
        let names = [(Person, "Lê Minh Tuấn"), (Person, "Trần Anh Tuấn")];
        assert!(cut("Anh Tuấn nghỉ.", &names).is_empty());
        // Somebody else, and a street.
        let one = [(Person, "Lê Minh Tuấn")];
        assert!(cut("Anh Tuấn Khải nghỉ. Nhà ở đường Lê Minh Tuấn.", &one).is_empty());
    }

    #[test]
    fn a_note_is_quoted_around_the_name() {
        let names = [(Person, "Trần Thị Bích")];
        let quote = quoted("Hỏi lại [[Trần Thị Bích]] về sổ đỏ.\nViệc khác", &names);
        assert_eq!(
            quote.as_deref(),
            Some("Hỏi lại [[Trần Thị Bích]] về sổ đỏ.")
        );
        assert_eq!(quoted("Không có ai.", &names), None);
    }
}
