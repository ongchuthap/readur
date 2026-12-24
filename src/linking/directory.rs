//! Every name already known, looked up in a text all at once.

use std::collections::HashMap;
use std::ops::Range;

use aho_corasick::{AhoCorasick, MatchKind};
use uuid::Uuid;

use super::orgs;
use super::text::{norm, Text};
use crate::parties::catalogue::PartyKind;

/// Fewer letters than this occur by chance.
const MIN_CHARS: usize = 5;

/// One name of one record.
#[derive(Debug, Clone)]
pub struct KnownName {
    pub party: Uuid,
    pub kind: PartyKind,
    pub name: String,
}

struct Entry {
    kind: PartyKind,
    norm: String,
    /// How it must be written when it is one short word, such as "EVN".
    exact: Option<String>,
}

/// The names of one user's records.
#[derive(Default)]
pub struct Directory {
    search: Option<AhoCorasick>,
    entries: Vec<Entry>,
    names: Vec<KnownName>,
    by_norm: HashMap<(PartyKind, String), Vec<usize>>,
    by_key: HashMap<String, Vec<usize>>,
}

impl Directory {
    pub fn new(names: Vec<KnownName>) -> Self {
        let mut directory = Self::default();
        for (i, known) in names.iter().enumerate() {
            let plain = norm(&known.name);
            let holders = directory
                .by_norm
                .entry((known.kind, plain.clone()))
                .or_default();
            holders.push(i);
            if known.kind == PartyKind::Organization {
                let key = orgs::key(&known.name);
                directory.by_key.entry(key).or_default().push(i);
            }
            if holders.len() > 1 {
                continue;
            }
            let one_word = !plain.contains(' ');
            let sign = one_word
                && known.kind == PartyKind::Organization
                && plain.len() >= 3
                && known.name.chars().filter(|c| c.is_uppercase()).count() >= 2;
            if sign || !one_word && plain.len() >= MIN_CHARS {
                directory.entries.push(Entry {
                    kind: known.kind,
                    norm: plain,
                    exact: sign.then(|| known.name.clone()),
                });
            }
        }
        let patterns = directory.entries.iter().map(|e| e.norm.as_bytes());
        directory.search = AhoCorasick::builder()
            .match_kind(MatchKind::LeftmostLongest)
            .build(patterns)
            .ok()
            .filter(|_| !directory.entries.is_empty());
        directory.names = names;
        directory
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// Records that go by a name, exactly but for accents, or for an organisation also by another
    /// way of shortening it.
    pub fn named(&self, kind: PartyKind, name: &str) -> Vec<&KnownName> {
        let exact = self.by_norm.get(&(kind, norm(name)));
        let found = match (exact, kind) {
            (Some(found), _) => Some(found),
            (None, PartyKind::Organization) => self.by_key.get(&orgs::key(name)),
            (None, PartyKind::Person) => None,
        };
        found
            .into_iter()
            .flatten()
            .map(|i| &self.names[*i])
            .collect()
    }

    /// Records whose name is one letter off, as recognition misreads one now and then.
    pub fn nearly_named(&self, kind: PartyKind, name: &str) -> Vec<&KnownName> {
        let plain = norm(name);
        if plain.len() < 8 {
            return Vec::new();
        }
        let near = |known: &&KnownName| known.kind == kind && one_off(&plain, &norm(&known.name));
        self.names.iter().filter(near).collect()
    }

    /// The places in a text where a known name stands, longest first where two start together.
    pub fn find(&self, text: &Text) -> Vec<(PartyKind, Range<usize>)> {
        let Some(search) = &self.search else {
            return Vec::new();
        };
        let bytes = text.plain.as_bytes();
        let part_of_word = |i: Option<usize>| {
            i.and_then(|i| bytes.get(i))
                .is_some_and(u8::is_ascii_alphanumeric)
        };
        // Names broken over two spaces or a line are read as one: the haystack has single spaces.
        let (joined, places) = single_spaced(&text.plain);
        search
            .find_iter(&joined)
            .filter_map(|m| {
                let entry = &self.entries[m.pattern().as_usize()];
                let span = places[m.start()]..places[m.end() - 1] + 1;
                let whole =
                    !part_of_word(span.start.checked_sub(1)) && !part_of_word(Some(span.end));
                (whole && written_as_name(text, &span, entry)).then_some((entry.kind, span))
            })
            .collect()
    }
}

/// The text with every stretch of blanks as one space, and where each byte came from.
fn single_spaced(plain: &str) -> (String, Vec<usize>) {
    let mut joined = String::with_capacity(plain.len());
    let mut places = Vec::with_capacity(plain.len());
    for (i, c) in plain.char_indices() {
        let blank = c.is_ascii_whitespace();
        if blank && joined.ends_with(' ') {
            continue;
        }
        joined.push(if blank { ' ' } else { c });
        places.push(i);
    }
    (joined, places)
}

/// A name of two words needs its capitals: "minh anh" and "an khang" are words too.
fn written_as_name(text: &Text, span: &Range<usize>, entry: &Entry) -> bool {
    if let Some(exact) = &entry.exact {
        return text.slice(span.start, span.end) == exact;
    }
    let bytes = text.plain.as_bytes();
    let starts = span
        .clone()
        .filter(|i| text.letter(*i) && (*i == 0 || !bytes[i - 1].is_ascii_alphanumeric()));
    let (mut words, mut capitals) = (0, 0);
    for start in starts {
        words += 1;
        capitals += usize::from(text.upper(start));
    }
    match entry.kind {
        PartyKind::Person => capitals == words || words >= 4 && capitals == 0,
        PartyKind::Organization => capitals > 0 || words >= 4,
    }
}

/// Whether two names differ by one letter read wrongly, left out or added.
fn one_off(a: &str, b: &str) -> bool {
    let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    if long.len() - short.len() > 1 || a == b {
        return false;
    }
    let (short, long) = (short.as_bytes(), long.as_bytes());
    let same = short.iter().zip(long).take_while(|(x, y)| x == y).count();
    if short.len() == long.len() {
        short[same + 1..] == long[same + 1..]
    } else {
        short[same..] == long[same + 1..]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn directory(names: &[(PartyKind, &str)]) -> Directory {
        let known = |(i, (kind, name)): (usize, &(PartyKind, &str))| KnownName {
            party: Uuid::from_u128(i as u128 + 1),
            kind: *kind,
            name: (*name).into(),
        };
        Directory::new(names.iter().enumerate().map(known).collect())
    }

    #[test]
    fn known_names_are_found_whole_longest_first_with_or_without_accents() {
        use PartyKind::*;
        let known = directory(&[
            (Person, "Nguyễn Văn An"),
            (Person, "Nguyễn Văn An Khang"),
            (Person, "Minh Anh"),
            (Organization, "EVN"),
        ]);
        let raw =
            "Gửi NGUYEN VAN  AN, Nguyễn Văn An Khang và Nguyễn Văn Ánh; minh anh em ở EVN, evn";
        let text = Text::new(raw);
        let found: Vec<_> = known
            .find(&text)
            .into_iter()
            .map(|(_, s)| text.words(s.start, s.end))
            .collect();
        assert_eq!(found, ["NGUYEN VAN AN", "Nguyễn Văn An Khang", "EVN"]);
    }

    #[test]
    fn records_are_looked_up_by_any_form_of_their_name() {
        use PartyKind::*;
        let known = directory(&[
            (Organization, "Công ty Cổ phần Sao Mai"),
            (Person, "Lê Thị Hoa"),
        ]);
        assert_eq!(known.named(Organization, "CTY CP SAO MAI").len(), 1);
        assert_eq!(known.named(Person, "Le Thi Hoa").len(), 1);
        assert_eq!(known.nearly_named(Person, "Lê Thi Hoá").len(), 0);
        assert_eq!(known.nearly_named(Person, "Lê Thị Hoe").len(), 1);
        assert_eq!(known.nearly_named(Person, "Lê Thị Hoan").len(), 1);
        assert_eq!(known.nearly_named(Person, "Lê Thị Huệ").len(), 0);
    }
}
