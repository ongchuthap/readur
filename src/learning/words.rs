//! The words of a text as documents are compared: folded like a search folds them, with numbers
//! apart from words. Vietnamese comes as syllables; pairs of neighbours make its words.

use crate::utils::accents::folded;

/// Letters or digits without a break, or a number with the marks inside it: "1.250.000",
/// "15/03/2026", "1953/QĐ-TTg".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    /// Small letters without accents.
    pub plain: String,
    /// Where it stands in the text, in bytes.
    pub start: usize,
    pub end: usize,
}

/// Longer runs are not words but tables, base64 or a failed recognition.
const LONGEST: usize = 40;

impl Word {
    pub fn is_number(&self) -> bool {
        self.plain.chars().any(char::is_numeric)
    }

    /// A number reduced to its form, so that two amounts or two dates count as the same word:
    /// "1.250.000" is "0.000.000".
    pub fn shape(&self) -> String {
        let digit = |c: char| if c.is_numeric() { '0' } else { c };
        self.plain.chars().map(digit).collect()
    }
}

/// A mark that belongs to a number when digits or letters follow at once.
fn joins(c: char) -> bool {
    matches!(c, '.' | ',' | '/' | '-' | ':')
}

/// Chinese, Japanese and Korean are written without spaces between words, or with endings grown
/// onto them. There each letter is a word, and pairs of neighbours do the rest.
fn stands_alone(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}'
        | '\u{ac00}'..='\u{d7a3}' | '\u{f900}'..='\u{faff}')
}

/// The words of `text` in order, at most `limit`.
pub fn words(text: &str, limit: usize) -> Vec<Word> {
    let mut found = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some((start, first)) = chars.next() {
        if found.len() == limit {
            break;
        }
        if !first.is_alphanumeric() {
            continue;
        }
        let mut end = start + first.len_utf8();
        let mut plain: String = folded(first).collect();
        let mut number = first.is_numeric();
        let whole = stands_alone(first);
        while let Some(&(at, c)) = chars.peek() {
            let next = text[at + c.len_utf8()..].chars().next();
            let goes_on = c.is_alphanumeric() && !whole && !stands_alone(c)
                || unicode_normalization::char::is_combining_mark(c)
                || number && joins(c) && next.is_some_and(char::is_alphanumeric);
            if !goes_on {
                break;
            }
            number |= c.is_numeric();
            plain.extend(folded(c));
            end = at + c.len_utf8();
            chars.next();
        }
        if !plain.is_empty() && plain.chars().count() <= LONGEST {
            found.push(Word { plain, start, end });
        }
    }
    found
}

/// FNV-1a over `parts`, then mixed so that every bit can be used. Stored in the database: a
/// change makes everything stored with it worthless.
pub fn hash(parts: &[&str]) -> u64 {
    let mut state = 0xcbf2_9ce4_8422_2325_u64;
    for part in parts {
        for byte in part.bytes().chain([0]) {
            state = (state ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    mix(state)
}

/// The finaliser of SplitMix64.
pub fn mix(mut state: u64) -> u64 {
    state = (state ^ (state >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    state = (state ^ (state >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    state ^ (state >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;
    use unicode_normalization::UnicodeNormalization;

    fn plain(text: &str) -> Vec<String> {
        words(text, 100).into_iter().map(|w| w.plain).collect()
    }

    #[test]
    fn words_are_folded_and_numbers_kept_whole() {
        let text = "HOÁ ĐƠN tiền điện, kỳ 03/2026: 1.250.000đ. Số 1953/QĐ-TTg.";
        let expected = [
            "hoa",
            "don",
            "tien",
            "dien",
            "ky",
            "03/2026",
            "1.250.000d",
            "so",
            "1953/qd-ttg",
        ];
        assert_eq!(plain(text), expected);
        let decomposed: String = text.nfd().collect();
        assert_eq!(plain(&decomposed), expected);
    }

    #[test]
    fn a_word_points_back_to_the_text() {
        let text = "– Điện lực";
        let found = words(text, 100);
        assert_eq!(&text[found[0].start..found[0].end], "Điện");
        assert_eq!(&text[found[1].start..found[1].end], "lực");
    }

    #[test]
    fn scripts_without_spaces_are_read_letter_by_letter() {
        assert_eq!(
            plain("東京電力 2026年"),
            ["東", "京", "電", "力", "2026", "年"]
        );
        assert_eq!(plain("전기요금청구서").len(), 7);
        assert!(words("٢٠٢٦", 5)[0].is_number());
    }

    #[test]
    fn numbers_of_one_form_are_one_word() {
        let found = words("1.250.000 9.310.500 bay", 100);
        assert_eq!(found[0].shape(), found[1].shape());
        assert!(found[0].is_number() && !found[2].is_number());
    }

    #[test]
    fn what_is_too_long_for_a_word_is_left_out() {
        assert_eq!(plain(&format!("a {} b", "x".repeat(500))), ["a", "b"]);
        assert_eq!(words(&"a ".repeat(500), 20).len(), 20);
    }
}
