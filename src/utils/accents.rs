//! Text compared without its accents, as Vietnamese is often typed or recognised without them.

use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

/// The lower-case base letters of `c`: "ễ" is "e", "Đ" is "d", a combining accent is nothing.
pub fn folded(c: char) -> impl Iterator<Item = char> {
    std::iter::once(c)
        .nfd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .map(|c| if c == 'đ' { 'd' } else { c })
}

/// The words of `text`, folded and separated by single spaces.
pub fn plain_words(text: &str) -> String {
    let plain: String = text.chars().flat_map(folded).collect();
    plain
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accents_go_however_they_are_written() {
        let composed = "CĂN CƯỚC Đỗ Thị-Hồng";
        let decomposed: String = composed.nfd().collect();
        assert_ne!(composed, decomposed);
        for text in [composed, decomposed.as_str()] {
            assert_eq!(plain_words(text), "can cuoc do thi hong");
        }
        assert_eq!(plain_words("  München 12.5 "), "munchen 12 5");
    }
}
