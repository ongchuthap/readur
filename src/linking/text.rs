//! A text with each letter reduced to its plain form, so rules can be written once for
//! "Họ và tên", "HỌ VÀ TÊN" and "Ho va ten", while every place found can be pointed to in the
//! text as it was stored.

use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

/// One letter with its accents, composed or not.
#[derive(Debug, Clone, Copy)]
struct Unit {
    byte: u32,
    utf16: u32,
    upper: bool,
    letter: bool,
}

/// Shorter lines end where they end; longer ones may have been broken.
const WRAPPED_FROM: usize = 60;
/// A colon this close to the start of a line makes it a field of a form.
const LABEL_WITHIN: usize = 40;

/// A line of its own with nothing but a full name.
fn is_signature(line: &str) -> bool {
    let words: Vec<&str> = line.split_whitespace().collect();
    (2..=5).contains(&words.len()) && super::persons::is_family_name(words[0])
}

/// `plain` is lower-case ASCII with exactly one byte for each unit of the text, so an index into
/// it is an index of a unit. What is neither letter, digit nor known punctuation is `\x01`.
pub struct Text<'a> {
    raw: &'a str,
    pub plain: String,
    units: Vec<Unit>,
}

/// The plain form of a character: its base letter, or the ASCII sign closest to it.
fn plain(c: char) -> u8 {
    let base = match c {
        'đ' | 'Đ' => 'd',
        '\u{a0}' | '\u{2002}'..='\u{200a}' | '\u{202f}' => ' ',
        '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
        '\u{2018}' | '\u{2019}' => '\'',
        '\u{201c}' | '\u{201d}' => '"',
        '\u{b7}' | '\u{2022}' | '\u{25cf}' => '*',
        c => c.nfd().next().unwrap_or(c),
    };
    if base.is_ascii() {
        base.to_ascii_lowercase() as u8
    } else {
        1
    }
}

impl<'a> Text<'a> {
    pub fn new(raw: &'a str) -> Self {
        let mut text = Self {
            raw,
            plain: String::with_capacity(raw.len()),
            units: Vec::with_capacity(raw.len()),
        };
        let mut utf16 = 0u32;
        for (byte, c) in raw.char_indices() {
            if !(is_combining_mark(c) && !text.units.is_empty()) {
                text.plain.push(plain(c) as char);
                text.units.push(Unit {
                    byte: byte as u32,
                    utf16,
                    upper: c.is_uppercase(),
                    letter: c.is_alphabetic(),
                });
            }
            utf16 += c.len_utf16() as u32;
        }
        let end = Unit {
            byte: raw.len() as u32,
            utf16,
            upper: false,
            letter: false,
        };
        text.units.push(end);
        text.join_wrapped_lines();
        text
    }

    /// Reads on where a long line was broken in the middle of a sentence or a name, as on
    /// paper: the line end becomes a space in `plain`.
    fn join_wrapped_lines(&mut self) {
        let mut joined = Vec::new();
        let lines: Vec<&str> = self.plain.split('\n').collect();
        // One line in twenty may be wider than the page is written: a stamp over its edge.
        let mut widths: Vec<usize> = lines.iter().map(|l| l.trim_end().len()).collect();
        widths.sort_unstable_by(|a, b| b.cmp(a));
        let widest = widths[widths.len() / 20];
        let mut start = 0;
        for pair in lines.windows(2) {
            let (line, next) = (pair[0], pair[1]);
            let end = start + line.len();
            start = end + 1;
            let line = line.trim_end();
            if line.len() < WRAPPED_FROM
                || line.len() * 4 < widest * 3
                || line.ends_with(['.', ':', ';'])
            {
                continue;
            }
            let goes_on = next.starts_with(|c: char| c.is_ascii_alphabetic())
                && (!self.units[start].upper
                    || self.units[start + 1].letter
                        && !self.units[start + 1].upper
                        && !next.bytes().take(LABEL_WITHIN).any(|b| b == b':')
                        && !is_signature(next));
            if goes_on {
                joined.push(end);
            }
        }
        if !joined.is_empty() {
            let mut bytes = std::mem::take(&mut self.plain).into_bytes();
            for end in joined {
                bytes[end] = b' ';
            }
            self.plain = String::from_utf8(bytes).expect("ASCII");
        }
    }

    /// How many units there are.
    pub fn len(&self) -> usize {
        self.plain.len()
    }

    pub fn is_empty(&self) -> bool {
        self.plain.is_empty()
    }

    pub fn upper(&self, at: usize) -> bool {
        self.units[at].upper
    }

    pub fn letter(&self, at: usize) -> bool {
        self.units[at].letter
    }

    /// The text between two units as it was stored.
    pub fn slice(&self, start: usize, end: usize) -> &'a str {
        &self.raw[self.units[start].byte as usize..self.units[end].byte as usize]
    }

    /// Where a unit is, counted as JavaScript counts: in UTF-16 code units.
    pub fn utf16(&self, at: usize) -> i32 {
        self.units[at].utf16 as i32
    }

    /// The unit at a UTF-16 position.
    pub fn unit_at(&self, utf16: i32) -> usize {
        let wanted = utf16.max(0) as u32;
        self.units
            .partition_point(|u| u.utf16 < wanted)
            .min(self.len())
    }

    /// Start and end of the line a unit is on.
    pub fn line(&self, at: usize) -> (usize, usize) {
        let start = self.plain[..at].rfind('\n').map_or(0, |i| i + 1);
        let end = self.plain[at..].find('\n').map_or(self.len(), |i| at + i);
        (start, end)
    }

    /// The lines as they were printed, those that were read on included; empty ones left out.
    pub fn printed_lines(&self) -> Vec<std::ops::Range<usize>> {
        let ends = (0..self.len())
            .filter(|i| self.raw.as_bytes()[self.units[*i].byte as usize] == b'\n')
            .chain([self.len()]);
        let mut start = 0;
        let mut lines = Vec::new();
        for end in ends {
            if !self.plain[start..end].trim().is_empty() {
                lines.push(start..end);
            }
            start = end + 1;
        }
        lines
    }

    /// The letters of a span with single spaces, composed.
    pub fn words(&self, start: usize, end: usize) -> String {
        let composed: String = self.slice(start, end).nfc().collect();
        composed.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// A stretch of at most `max` units around a span, cut at line ends or between words.
    pub fn quote(&self, start: usize, end: usize, max: usize) -> (usize, usize) {
        let (mut a, mut b) = (self.line(start).0, self.line(end).1);
        let bytes = self.plain.as_bytes();
        let room = max.saturating_sub(end - start) / 2;
        if start - a > room {
            a = start - room;
            while a < start && !bytes[a].is_ascii_whitespace() {
                a += 1;
            }
        }
        if b - end > room {
            b = end + room;
            while b > end && !bytes[b - 1].is_ascii_whitespace() {
                b -= 1;
            }
        }
        while a < start && bytes[a].is_ascii_whitespace() {
            a += 1;
        }
        while b > end && bytes[b - 1].is_ascii_whitespace() {
            b -= 1;
        }
        (a, b)
    }
}

/// A name as names are compared: plain lower case, one space between words.
pub fn norm(name: &str) -> String {
    let text: String = Text::new(name).plain;
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether a name was written with Vietnamese accents.
pub fn accented(name: &str) -> bool {
    name.chars().any(|c| c.is_alphabetic() && !c.is_ascii())
}

/// Whether two names are spelt with the same accents, wherever in the syllable the tone is put:
/// "Hoà" and "Hòa" are one spelling.
pub fn same_accents(a: &str, b: &str) -> bool {
    let words = |name: &str| -> Vec<(String, Vec<char>)> {
        let word = |w: &str| {
            let mut marks = Vec::new();
            let mut letters = String::new();
            for c in w.to_lowercase().nfd() {
                match c {
                    'đ' => {
                        letters.push('d');
                        marks.push(c);
                    }
                    c if is_combining_mark(c) => marks.push(c),
                    c => letters.push(c),
                }
            }
            marks.sort_unstable();
            (letters, marks)
        };
        name.split_whitespace().map(word).collect()
    };
    words(a) == words(b)
}

/// A name in the usual letters: "NGUYỄN VĂN AN" becomes "Nguyễn Văn An".
pub fn title_case(name: &str) -> String {
    let word = |w: &str| {
        let mut chars = w.chars();
        let first = chars
            .next()
            .map(|c| c.to_uppercase().collect::<String>())
            .unwrap_or_default();
        first + &chars.as_str().to_lowercase()
    };
    name.split(' ').map(word).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_the_same_in_every_unit() {
        let raw = "📄 Ông Đỗ Văn Ấn, số 5";
        let decomposed: String = raw.nfd().collect();
        for raw in [raw, decomposed.as_str()] {
            let text = Text::new(raw);
            assert_eq!(text.len(), text.plain.len());
            let at = text.plain.find("do van an").unwrap();
            assert_eq!(text.words(at, at + 9), "Đỗ Văn Ấn");
            let utf16: Vec<u16> = raw.encode_utf16().collect();
            let (a, b) = (text.utf16(at) as usize, text.utf16(at + 9) as usize);
            let cut = String::from_utf16(&utf16[a..b]).unwrap();
            assert_eq!(cut, text.slice(at, at + 9));
            assert_eq!(text.unit_at(a as i32), at);
        }
    }

    #[test]
    fn a_quote_stays_on_its_line_and_between_words() {
        let text = Text::new("dòng một\nHọ và tên: Lê Thị Hoa, sinh năm 1960\ndòng ba");
        let at = text.plain.find("le thi hoa").unwrap();
        let (a, b) = text.quote(at, at + 10, 200);
        assert_eq!(text.slice(a, b), "Họ và tên: Lê Thị Hoa, sinh năm 1960");
        let (a, b) = text.quote(at, at + 10, 24);
        assert_eq!(text.slice(a, b), "tên: Lê Thị Hoa, sinh");
    }

    #[test]
    fn a_broken_line_is_read_on_but_a_form_is_not() {
        let long = "Hôm nay cả nhà gặp lại bạn cũ của ba ở quán gần chợ, đó là Trịnh Thị";
        let text = Text::new(&format!("{long}\nLan Nhung, giờ làm\nở huyện")).plain;
        assert!(text.contains("trinh thi lan nhung") && text.contains("lam\no"));
        let text = Text::new(&format!("{long}\nSinh ngày: 01/02/1960")).plain;
        assert!(text.contains("thi\nsinh"));
    }

    #[test]
    fn names_are_compared_without_accents_or_case() {
        assert_eq!(norm("  ĐỖ  Văn\u{a0}Ấn "), "do van an");
        assert_eq!(title_case("NGUYỄN VĂN AN"), "Nguyễn Văn An");
        assert!(accented("Đỗ") && !accented("Do Van An"));
        assert!(same_accents("Lê Hoà", "LÊ HÒA") && !same_accents("Lê Hùng", "Lê Hưng"));
    }
}
