//! Document names chosen by people, agents or models.

use crate::models::knowledge::{DocumentProfile, MAX_NAME_CHARS};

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

/// `name` without its extension.
pub(super) fn stem(name: &str) -> &str {
    extension(name).map_or(name, |ext| &name[..name.len() - ext.len() - 1])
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

/// Longest part of a subject that goes into a name.
pub(super) const MAX_SUBJECT_CHARS: usize = 120;

/// A name from what the paper says of itself, as a model would suggest one: "Quyết định
/// 2258-QĐ-TTg - Ban hành Kế hoạch …". `None` when it says no more than its kind.
pub fn from_letterhead(profile: &DocumentProfile, subject: Option<&str>) -> Option<String> {
    let kind = profile.document_type.as_deref()?;
    let number = profile.document_number.as_deref();
    let subject = subject.map(|s| at_a_word(s, MAX_SUBJECT_CHARS));
    let mut name = capitalised(kind);
    if let Some(number) = number {
        name = format!("{name} {number}");
    }
    let about = subject.or_else(|| profile.correspondent.clone());
    if number.is_none() && about.is_none() {
        return None;
    }
    if let Some(about) = about {
        name = format!("{name} - {about}");
    }
    document_name(&name, &profile.name)
}

pub(super) fn capitalised(words: &str) -> String {
    let mut chars = words.chars();
    let first = chars.next().map(|c| c.to_uppercase().to_string());
    first.unwrap_or_default() + chars.as_str()
}

/// The start of `text`, not longer than `max` characters and not cut within a word.
pub(super) fn at_a_word(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let start: String = text.chars().take(max).collect();
    let end = start.rfind(' ').unwrap_or(start.len());
    start[..end].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(wanted: &str, current: &str) -> Option<String> {
        document_name(wanted, current)
    }

    #[test]
    fn a_paper_is_named_after_its_head() {
        let mut paper = DocumentProfile {
            name: "scan 001.PDF".into(),
            document_type: Some("quyết định".into()),
            document_number: Some("1204/QĐ-UBND".into()),
            ..Default::default()
        };
        let about = Some("Về việc trồng cây xanh");
        assert_eq!(
            from_letterhead(&paper, about).as_deref(),
            Some("Quyết định 1204-QĐ-UBND - Về việc trồng cây xanh.PDF")
        );
        let long = "trồng cây ".repeat(40);
        let named = from_letterhead(&paper, Some(&long)).unwrap();
        assert!(named.ends_with("trồng cây.PDF"), "{named}");
        assert!(named.chars().count() < 160, "{named}");

        paper.document_number = None;
        assert_eq!(from_letterhead(&paper, None), None);
        paper.correspondent = Some("Sở Xây dựng".into());
        assert_eq!(
            from_letterhead(&paper, None).as_deref(),
            Some("Quyết định - Sở Xây dựng.PDF")
        );
        paper.document_type = None;
        assert_eq!(from_letterhead(&paper, about), None);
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
