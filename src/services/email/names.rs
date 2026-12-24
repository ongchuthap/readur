//! Text and file names as mail headers write them: RFC 2047 words, RFC 2231 parameters, and
//! the plain bytes some programs send in whatever encoding they were written in.

use encoding_rs::{Encoding, UTF_8, WINDOWS_1252, WINDOWS_1258};
use unicode_normalization::UnicodeNormalization;

use crate::utils::file_types;

/// Longest file name kept, in characters.
const MAX_NAME_CHARS: usize = 200;

/// The text of a header value. `charset` is what the message says about its own text, used for
/// bytes that say nothing about themselves.
pub fn header_text(raw: &[u8], charset: Option<&str>) -> String {
    let raw = unfolded(raw);
    let mut out = String::new();
    let mut rest: &[u8] = &raw;
    while let Some((before, first, after)) = next_word(rest) {
        out.push_str(&decoded(before, charset));
        let (words, remaining) = words_in_a_row(first, after);
        out.push_str(&words);
        rest = remaining;
    }
    out.push_str(&decoded(rest, charset));
    out.nfc()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .to_string()
}

struct Word<'a> {
    charset: &'a [u8],
    bytes: Vec<u8>,
}

/// A word may end in the middle of a letter that the next word of the same charset completes, so
/// those are put together before they are decoded.
fn words_in_a_row<'a>(first: Word<'a>, mut rest: &'a [u8]) -> (String, &'a [u8]) {
    let mut text = String::new();
    let mut run = first;
    while let Some((between, next, after)) = next_word(rest) {
        if !between.iter().all(u8::is_ascii_whitespace) {
            break;
        }
        if next.charset.eq_ignore_ascii_case(run.charset) {
            run.bytes.extend(next.bytes);
        } else {
            text.push_str(&word_text(&run));
            run = next;
        }
        rest = after;
    }
    text.push_str(&word_text(&run));
    (text, rest)
}

fn word_text(word: &Word) -> String {
    decoded(&word.bytes, std::str::from_utf8(word.charset).ok())
}

/// The first `=?charset?B?…?=` in `raw`, with what is before and after it.
fn next_word(raw: &[u8]) -> Option<(&[u8], Word<'_>, &[u8])> {
    let mut from = 0;
    while let Some(start) = find(&raw[from..], b"=?").map(|at| at + from) {
        if let Some((word, after)) = word_at(&raw[start + 2..]) {
            return Some((&raw[..start], word, after));
        }
        from = start + 2;
    }
    None
}

fn word_at(raw: &[u8]) -> Option<(Word<'_>, &[u8])> {
    let charset_end = raw.iter().position(|b| *b == b'?')?;
    let encoding = *raw.get(charset_end + 1)?;
    if raw.get(charset_end + 2) != Some(&b'?') {
        return None;
    }
    let text = &raw[charset_end + 3..];
    let end = find(text, b"?=")?;
    let bytes = match encoding {
        b'B' | b'b' => base64_bytes(&text[..end]).0,
        b'Q' | b'q' => q_bytes(&text[..end]),
        _ => return None,
    };
    // RFC 2231 allows a language after the charset: "utf-8*vi".
    let charset = raw[..charset_end].split(|b| *b == b'*').next()?;
    Some((Word { charset, bytes }, &text[end + 2..]))
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Decodes base64, skipping whatever is not base64. The flag tells whether it ended where a
/// group of four ends, as it does unless something was cut off.
pub fn base64_bytes(text: &[u8]) -> (Vec<u8>, bool) {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut group, mut count) = (0u32, 0u8);
    for byte in text {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => {
                push_group(&mut out, group, count);
                (group, count) = (0, 0);
                continue;
            }
            _ => continue,
        };
        group = (group << 6) | u32::from(value);
        count += 1;
        if count == 4 {
            push_group(&mut out, group, count);
            (group, count) = (0, 0);
        }
    }
    push_group(&mut out, group, count);
    (out, count == 0)
}

fn push_group(out: &mut Vec<u8>, group: u32, count: u8) {
    if count < 2 {
        return;
    }
    let bytes = (group << (6 * (4 - u32::from(count)))).to_be_bytes();
    out.extend_from_slice(&bytes[1..usize::from(count)]);
}

fn q_bytes(text: &[u8]) -> Vec<u8> {
    let spaced: Vec<u8> = text
        .iter()
        .map(|b| if *b == b'_' { b' ' } else { *b })
        .collect();
    hex_escapes(&spaced, b'=')
}

/// Replaces `=C3` or `%C3` with the byte; an escape that is not one stays as it is.
fn hex_escapes(text: &[u8], mark: u8) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut at = 0;
    while at < text.len() {
        let hex = (text[at] == mark)
            .then(|| text.get(at + 1..at + 3))
            .flatten()
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        match hex {
            Some(byte) => {
                out.push(byte);
                at += 3;
            }
            None => {
                out.push(text[at]);
                at += 1;
            }
        }
    }
    out
}

fn unfolded(raw: &[u8]) -> Vec<u8> {
    raw.iter()
        .copied()
        .filter(|b| *b != b'\r' && *b != b'\n')
        .collect()
}

fn decoded(bytes: &[u8], charset: Option<&str>) -> String {
    let named = charset.and_then(|label| Encoding::for_label(label.trim().as_bytes()));
    if let Ok(text) = std::str::from_utf8(bytes) {
        // Every other encoding a header uses writes these as they are, save the few that hide
        // letters behind escapes.
        if bytes.is_ascii() && named.is_some_and(|e| !e.is_ascii_compatible()) {
            return decode_with(named, bytes);
        }
        // Text that happens to be valid UTF-8 is hardly ever anything else, whatever its label.
        if bytes.is_ascii() || named.is_none_or(|e| e == UTF_8 || e.is_single_byte()) {
            return text.to_string();
        }
    }
    decode_with(named.filter(|e| *e != UTF_8), bytes)
}

fn decode_with(encoding: Option<&'static Encoding>, bytes: &[u8]) -> String {
    let encoding = encoding.unwrap_or_else(|| guessed(bytes));
    encoding.decode_without_bom_handling(bytes).0.into_owned()
}

/// Windows-1258 and ISO-8859-1 share most letters. Only the Vietnamese one has bytes for tone
/// marks, which stand right after a vowel, where the others have capitals or rare letters.
fn guessed(bytes: &[u8]) -> &'static Encoding {
    const TONES: [u8; 5] = [0xCC, 0xD2, 0xDE, 0xEC, 0xF2];
    const VOWELS: &[u8] = b"aeiouyAEIOUY\xC2\xC3\xCA\xD4\xD5\xDD\xE2\xE3\xEA\xF4\xF5\xFD";
    let toned = bytes
        .windows(2)
        .any(|pair| VOWELS.contains(&pair[0]) && TONES.contains(&pair[1]));
    if toned {
        WINDOWS_1258
    } else {
        WINDOWS_1252
    }
}

/// The bytes of parameter `name` as they are, for a value that is not text.
pub fn raw_parameter(header: &[u8], name: &str) -> Option<Vec<u8>> {
    parameters(&unfolded(header))
        .into_iter()
        .find(|(key, value)| key == name && !value.is_empty())
        .map(|(_, value)| value)
}

/// What a header with parameters says before them, in lower case: `application/pdf`.
pub fn main_value(header: &[u8]) -> String {
    let value = header.split(|b| *b == b';').next().unwrap_or_default();
    String::from_utf8_lossy(value)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase()
}

/// The value of parameter `name` of a `Content-Type` or `Content-Disposition` header.
pub fn parameter(header: &[u8], name: &str, charset: Option<&str>) -> Option<String> {
    let parameters = parameters(&unfolded(header));
    let extended = format!("{name}*");
    let mut segments: Vec<(u32, bool, &[u8])> = parameters
        .iter()
        .filter_map(|(key, value)| {
            let suffix = key.strip_prefix(extended.as_str())?;
            let (number, encoded) = match suffix.strip_suffix('*') {
                Some(number) => (number, true),
                None => (suffix, suffix.is_empty()),
            };
            let number = if number.is_empty() {
                0
            } else {
                number.parse().ok()?
            };
            Some((number, encoded, value.as_slice()))
        })
        .collect();
    if segments.is_empty() {
        let (_, value) = parameters.iter().find(|(key, _)| key == name)?;
        return Some(header_text(value, charset)).filter(|text| !text.is_empty());
    }
    segments.sort_by_key(|(number, ..)| *number);
    Some(joined_segments(&segments, charset)).filter(|text| !text.is_empty())
}

/// `UTF-8'vi'H%C3%B3a`, perhaps cut into numbered pieces of which only the first names a charset.
fn joined_segments(segments: &[(u32, bool, &[u8])], charset: Option<&str>) -> String {
    let mut own_charset = None;
    let mut bytes = Vec::new();
    for (index, (_, encoded, value)) in segments.iter().enumerate() {
        let mut value = *value;
        if index == 0 && *encoded {
            let mut parts = value.splitn(3, |b| *b == b'\'');
            if let (Some(label), Some(_), Some(text)) = (parts.next(), parts.next(), parts.next()) {
                own_charset = std::str::from_utf8(label).ok().filter(|l| !l.is_empty());
                value = text;
            }
        }
        if *encoded {
            bytes.extend(hex_escapes(value, b'%'));
        } else {
            bytes.extend_from_slice(value);
        }
    }
    decoded(&bytes, own_charset.or(charset)).nfc().collect()
}

/// The `name=value` pairs after the first `;`, names in lower case, quotes taken off.
fn parameters(header: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut found = Vec::new();
    let Some(start) = header.iter().position(|b| *b == b';') else {
        return found;
    };
    let mut rest = &header[start + 1..];
    while !rest.is_empty() {
        let end = rest.iter().position(|b| matches!(b, b'=' | b';'));
        let Some(end) = end else { break };
        let name = String::from_utf8_lossy(&rest[..end])
            .trim()
            .to_ascii_lowercase();
        let is_pair = rest[end] == b'=';
        rest = &rest[end + 1..];
        if is_pair {
            let (value, after) = parameter_value(rest);
            found.push((name, value));
            rest = after;
        }
    }
    found
}

fn parameter_value(raw: &[u8]) -> (Vec<u8>, &[u8]) {
    let raw = raw.trim_ascii_start();
    if raw.first() != Some(&b'"') {
        let end = raw.iter().position(|b| *b == b';').unwrap_or(raw.len());
        return (
            raw[..end].trim_ascii().to_vec(),
            raw.get(end + 1..).unwrap_or_default(),
        );
    }
    let mut value = Vec::new();
    let mut at = 1;
    while at < raw.len() && raw[at] != b'"' {
        // Only quotes and backslashes are escaped; Outlook sends Windows paths as they are.
        if raw[at] == b'\\' && matches!(raw.get(at + 1), Some(b'"' | b'\\')) {
            at += 1;
        }
        value.push(raw[at]);
        at += 1;
    }
    let after = raw.get(at + 1..).unwrap_or_default();
    let next = after
        .iter()
        .position(|b| *b == b';')
        .map_or(after.len(), |p| p + 1);
    (value, &after[next..])
}

/// A name that is safe to show and to save: the last part of a path, without control
/// characters or marks that turn the direction of text, never empty, and with an extension
/// that says what the file is.
pub fn file_name(given: Option<&str>, mime_type: &str, data: &[u8]) -> String {
    let composed: String = given.unwrap_or_default().nfc().collect();
    let last = composed.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = last
        .chars()
        .filter(|c| !c.is_control() && !is_direction_mark(*c))
        .collect();
    let clean = clean.trim().trim_end_matches(['.', ' ']);
    let (stem, extension) = match clean.rsplit_once('.') {
        Some((stem, extension)) if !extension.contains(' ') => (stem.trim(), Some(extension)),
        _ => (clean, None),
    };
    let stem = if stem.trim_matches('.').is_empty() {
        "attachment"
    } else {
        stem
    };

    let says_what_it_is = extension.is_some_and(|e| file_types::is_known(&e.to_lowercase()));
    let extension = match (extension, says_what_it_is) {
        (Some(extension), true) => extension.to_string(),
        (extension, _) => {
            let real = extension_from_content(mime_type, data);
            [extension.map(str::to_string), real]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(".")
        }
    };
    let room = MAX_NAME_CHARS
        .saturating_sub(extension.chars().count() + 1)
        .max(1);
    let stem: String = stem.chars().take(room).collect();
    if extension.is_empty() {
        stem
    } else {
        format!(
            "{stem}.{}",
            extension
                .chars()
                .take(MAX_NAME_CHARS / 2)
                .collect::<String>()
        )
    }
}

fn is_direction_mark(c: char) -> bool {
    matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

fn extension_from_content(mime_type: &str, data: &[u8]) -> Option<String> {
    file_types::extension_of(mime_type)
        .or_else(|| infer::get(data).and_then(|kind| file_types::extension_of(kind.mime_type())))
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    const INVOICE: &str = "Hóa đơn tháng 12.pdf";

    #[test]
    fn encoded_words_are_read() {
        for raw in [
            "=?UTF-8?B?SMOzYSDEkcahbiB0aMOhbmcgMTIucGRm?=",
            "=?utf-8*vi?Q?H=C3=B3a_=C4=91=C6=A1n_th=C3=A1ng_12.pdf?=",
            "=?UTF-8?Q?H=C3=B3a_=C4=91=C6?=\r\n =?UTF-8?Q?=A1n_th=C3=A1ng_12.pdf?=",
        ] {
            assert_eq!(header_text(raw.as_bytes(), None), INVOICE, "{raw}");
        }
        assert_eq!(
            header_text(b"Re: =?iso-8859-1?Q?Caf=E9?= bill =?no", None),
            "Re: Café bill =?no"
        );
        assert_eq!(
            header_text(b"=?UTF-8?Q?a?= =?ISO-8859-1?Q?=E9?= b", None),
            "aé b"
        );
    }

    #[test]
    fn japanese_that_hides_behind_escapes_is_read() {
        let raw = b"=?ISO-2022-JP?B?GyRCQEE1YT1xGyhC?=";
        assert_eq!(header_text(raw, None), "請求書");
    }

    /// "Hóa đơn" as Windows-1258 writes it, with the tone after the letter.
    const RAW_1258: &[u8] = b"Ho\xECa \xF0\xF5n.pdf";

    #[test]
    fn bytes_without_a_charset_are_guessed() {
        assert_eq!(header_text(RAW_1258, None), "Hóa đơn.pdf");
        assert_eq!(header_text(RAW_1258, Some("windows-1258")), "Hóa đơn.pdf");
        assert_eq!(
            header_text(b"Rechnung M\xFCller.pdf", None),
            "Rechnung Müller.pdf"
        );
        assert_eq!(
            header_text(b"R\xE9sum\xE9 pi\xF9.pdf", None),
            "Résumé più.pdf"
        );
        assert_eq!(
            header_text("Hóa đơn.pdf".as_bytes(), Some("us-ascii")),
            "Hóa đơn.pdf"
        );
    }

    #[test]
    fn both_unicode_forms_become_one() {
        let apart: String = INVOICE.nfd().collect();
        assert_ne!(apart, INVOICE);
        assert_eq!(header_text(apart.as_bytes(), None), INVOICE);
        assert_eq!(file_name(Some(&apart), "application/pdf", b""), INVOICE);
    }

    fn named(header: &[u8]) -> Option<String> {
        parameter(header, "filename", None)
    }

    #[test]
    fn parameters_are_read_in_every_form() {
        assert_eq!(
            named(b"attachment; filename=\"a;b \\\"c\\\".pdf\"; size=3").unwrap(),
            "a;b \"c\".pdf"
        );
        assert_eq!(
            named(b"attachment;FileName = plain name.pdf ; x=1").unwrap(),
            "plain name.pdf"
        );
        assert_eq!(
            named(b"attachment; filename=\"H?a.pdf\";\r\n filename*=UTF-8'vi'H%C3%B3a%20%C4%91%C6%A1n.pdf").unwrap(),
            "Hóa đơn.pdf"
        );
        assert_eq!(
            named(b"attachment; filename=\"=?UTF-8?B?SMOzYSDEkcahbiB0aMOhbmcgMTIucGRm?=\"")
                .unwrap(),
            INVOICE
        );
        assert_eq!(named(RAW_1258), None);
        assert_eq!(named(b"attachment; filename=\"\""), None);
        assert_eq!(
            named(b"attachment; filename=\"never closed.pdf").unwrap(),
            "never closed.pdf"
        );
        assert_eq!(named(b"attachment; filename"), None);
    }

    /// The letter "đ" is cut in two, and the pieces come out of order.
    #[test]
    fn pieces_of_a_long_name_are_joined() {
        let header = b"attachment; filename*1*=%91%C6%A1n; filename*2=\".pdf\"; filename*0*=utf-8''H%C3%B3a%20%C4";
        assert_eq!(named(header).unwrap(), "Hóa đơn.pdf");
        let old = b"attachment; filename*0*=windows-1258''Ho%EC; filename*1*=a%20%F0%F5n.pdf";
        assert_eq!(named(old).unwrap(), "Hóa đơn.pdf");
    }

    #[test]
    fn names_cannot_leave_their_folder() {
        let safe = |name: &str| file_name(Some(name), "application/pdf", b"");
        assert_eq!(safe("../../etc/passwd.pdf"), "passwd.pdf");
        assert_eq!(safe("C:\\Users\\An\\scan.pdf"), "scan.pdf");
        assert_eq!(safe(".."), "attachment.pdf");
        assert_eq!(safe("a/"), "attachment.pdf");
        assert_eq!(safe(".pdf"), "attachment.pdf");
        assert_eq!(safe("bill\u{0}\r\n\u{202E}fdp.pdf. "), "billfdp.pdf");
    }

    #[test]
    fn a_name_says_what_the_file_is() {
        assert_eq!(file_name(None, "application/pdf", b""), "attachment.pdf");
        assert_eq!(
            file_name(None, "application/octet-stream", b"%PDF-1.7 "),
            "attachment.pdf"
        );
        assert_eq!(file_name(Some("scan"), "image/jpeg", b""), "scan.jpg");
        assert_eq!(
            file_name(Some("Kỳ 12.2026"), "application/pdf", b""),
            "Kỳ 12.2026.pdf"
        );
        assert_eq!(
            file_name(Some("1. Hợp đồng"), "application/pdf", b""),
            "1. Hợp đồng.pdf"
        );
        assert_eq!(file_name(Some("a.ZIP"), "application/zip", b""), "a.ZIP");
        assert_eq!(
            file_name(Some("INVOICE.PDF"), "application/x-foo", b""),
            "INVOICE.PDF"
        );
        let long = file_name(Some(&format!("{}.pdf", "ố".repeat(400))), "", b"");
        assert_eq!(long.chars().count(), MAX_NAME_CHARS);
        assert!(long.ends_with(".pdf"));
    }

    #[test]
    fn base64_tells_whether_something_is_missing() {
        assert_eq!(base64_bytes(b"aGVs\r\nbG8="), (b"hello".to_vec(), true));
        assert_eq!(base64_bytes(b"aGVs*bG8"), (b"hello".to_vec(), false));
        assert_eq!(base64_bytes(b""), (vec![], true));
    }
}
