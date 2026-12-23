//! Document names chosen by people, agents or models.

use crate::models::knowledge::MAX_NAME_CHARS;

/// Longest extension that is kept as one; anything longer after a dot is part of the name.
const MAX_EXTENSION_CHARS: usize = 10;

/// The extension of `name` without its dot, if it has one.
fn extension(name: &str) -> Option<&str> {
    let (stem, ext) = name.rsplit_once('.')?;
    let plausible = !stem.is_empty()
        && !ext.is_empty()
        && ext.len() <= MAX_EXTENSION_CHARS
        && ext.chars().all(|c| c.is_ascii_alphanumeric());
    plausible.then_some(ext)
}

/// `wanted` as a file name: characters that file systems refuse become `-`, whitespace is
/// collapsed, the extension of `current` is added unless already there, and the stem is cut so
/// the whole fits [`MAX_NAME_CHARS`]. `None` when nothing usable is left.
pub fn document_name(wanted: &str, current: &str) -> Option<String> {
    let cleaned: String = wanted
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let suffix = extension(current)
        .map(|e| format!(".{e}"))
        .unwrap_or_default();
    let stem = match cleaned.len().checked_sub(suffix.len()) {
        Some(at) if cleaned.is_char_boundary(at) && cleaned[at..].eq_ignore_ascii_case(&suffix) => {
            &cleaned[..at]
        }
        _ => &cleaned[..],
    };
    let stem: String = stem
        .trim_start_matches(['.', ' '])
        .chars()
        .take(MAX_NAME_CHARS - suffix.len())
        .collect();
    let stem = stem.trim_end_matches(['.', ' ']);
    stem.chars()
        .any(char::is_alphanumeric)
        .then(|| format!("{stem}{suffix}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(wanted: &str, current: &str) -> Option<String> {
        document_name(wanted, current)
    }

    #[test]
    fn the_extension_is_kept_and_not_doubled() {
        assert_eq!(
            name("Hóa đơn điện", "scan.pdf").unwrap(),
            "Hóa đơn điện.pdf"
        );
        assert_eq!(name("Hóa đơn.PDF", "scan.pdf").unwrap(), "Hóa đơn.pdf");
        assert_eq!(name("v1.2 notes", "scan.pdf").unwrap(), "v1.2 notes.pdf");
        assert_eq!(name("README", "LICENSE").unwrap(), "README");
    }

    #[test]
    fn unsafe_characters_are_replaced() {
        assert_eq!(
            name("  Invoice 12/2026:\n\"final\" ", "a.pdf").unwrap(),
            "Invoice 12-2026- -final-.pdf"
        );
        assert_eq!(
            name("../../etc/passwd", "a.txt").unwrap(),
            "-..-etc-passwd.txt"
        );
    }

    #[test]
    fn a_name_without_content_is_refused() {
        for wanted in ["", "   ", "...", ".pdf", "///"] {
            assert_eq!(name(wanted, "a.pdf"), None, "{wanted:?}");
        }
    }

    #[test]
    fn long_names_are_cut_on_characters_and_keep_the_extension() {
        let long = name(&"ế".repeat(400), "a.pdf").unwrap();
        assert_eq!(long.chars().count(), MAX_NAME_CHARS);
        assert!(long.ends_with("ế.pdf"));
    }
}
