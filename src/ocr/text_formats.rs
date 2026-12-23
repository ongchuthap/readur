//! Text of the formats that hold it as such: plain text in all its kinds (Markdown, CSV, JSON,
//! XML, source code), web pages, PowerPoint slides and OpenDocument files.

use std::io::Read;

use anyhow::{anyhow, Result};
use quick_xml::events::Event;
use tracing::warn;

use super::xml_extractor::{
    ExtractionContext, OfficeExtractionError, OfficeExtractionResult, XmlOfficeExtractor,
};

const PPTX: &str = "application/vnd.openxmlformats-officedocument.presentationml.presentation";
const OPEN_DOCUMENT: &str = "application/vnd.oasis.opendocument.";

/// Whether files of this type are read as the text they are.
pub fn is_text(mime_type: &str) -> bool {
    let essence = mime_type.split(';').next().unwrap_or_default().trim();
    // Rich text is text with control words, which would be indexed as if they were words.
    (essence.starts_with("text/") && !matches!(essence, "text/rtf" | "text/richtext"))
        || matches!(
            essence,
            "application/json"
                | "application/xml"
                | "application/yaml"
                | "application/x-yaml"
                | "application/toml"
                | "application/javascript"
                | "application/x-sh"
                | "application/sql"
        )
}

/// Whether `text_of_archive` reads files of this type.
pub fn is_slides_or_open_document(mime_type: &str) -> bool {
    mime_type == PPTX || mime_type.starts_with(OPEN_DOCUMENT)
}

/// The text of a text file, at most 10 MB of it.
pub async fn read(path: &str, mime_type: &str) -> Result<String> {
    // Read into memory whole, so a huge file is refused first.
    const MAX_FILE_SIZE: u64 = 50 * 1024 * 1024;
    const MAX_TEXT_SIZE: usize = 10 * 1024 * 1024;
    let megabytes = |bytes: u64| bytes as f64 / (1024.0 * 1024.0);

    let file_size = tokio::fs::metadata(path).await?.len();
    if file_size > MAX_FILE_SIZE {
        return Err(anyhow!(
            "Text file too large: {:.1} MB (max: {:.1} MB). Consider splitting the file.",
            megabytes(file_size),
            megabytes(MAX_FILE_SIZE)
        ));
    }
    // U+0000 is stripped where the text is bound for PostgreSQL (db::sanitize)
    let text = decode(&tokio::fs::read(path).await?, mime_type);
    if text.len() > MAX_TEXT_SIZE {
        warn!(
            "Text of {path} is too long ({} bytes), truncating to {MAX_TEXT_SIZE}",
            text.len()
        );
        return Ok(format!(
            "{}... [TEXT TRUNCATED DUE TO SIZE]",
            cut(&text, MAX_TEXT_SIZE)
        ));
    }
    Ok(text.trim().to_string())
}

/// The text in the bytes of a text file. UTF-16 is recognised by its byte order mark; anything
/// else is read as UTF-8, with a replacement character where it is not.
fn decode(bytes: &[u8], mime_type: &str) -> String {
    let utf16 = |bytes: &[u8], unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes.chunks_exact(2).map(|b| unit([b[0], b[1]])).collect();
        String::from_utf16_lossy(&units)
    };
    let text = match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    };
    if mime_type.starts_with("text/html") {
        text_of_html(&text)
    } else {
        text
    }
}

/// At most `max` bytes of `text`, cut between characters.
fn cut(text: &str, max: usize) -> &str {
    &text[..text.floor_char_boundary(max)]
}

/// The words of a web page: no tags, scripts, styles or comments.
fn text_of_html(html: &str) -> String {
    let mut out = String::with_capacity(html.len() / 2);
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let closing = if rest.starts_with("<!--") {
            "-->"
        } else if starts_with_tag(rest, "script") {
            "</script>"
        } else if starts_with_tag(rest, "style") {
            "</style>"
        } else if rest[1..].starts_with(|c: char| c.is_ascii_alphabetic() || "/!?".contains(c)) {
            ">"
        } else {
            // A "<" that opens nothing, as in "a < b".
            out.push('<');
            rest = &rest[1..];
            continue;
        };
        let end = find_ignoring_case(rest, closing).map_or(rest.len(), |at| at + closing.len());
        // Inline tags may stand inside a word; every other tag ends one.
        let inline = [
            "b", "i", "u", "a", "em", "strong", "span", "sup", "sub", "mark", "font",
        ];
        let name = rest[1..].trim_start_matches('/');
        if !inline.iter().any(|tag| starts_with_name(name, tag)) {
            out.push('\n');
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    tidy(&html_escape::decode_html_entities(&out))
}

/// `text` without blank lines or space around its lines.
fn tidy(text: &str) -> String {
    let lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    lines.collect::<Vec<_>>().join("\n")
}

fn starts_with_tag(html: &str, tag: &str) -> bool {
    starts_with_name(&html[1..], tag)
}

/// Whether `text` starts with the tag name `name`, and not with a longer one.
fn starts_with_name(text: &str, name: &str) -> bool {
    text.get(..name.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(name))
        && !text[name.len()..].starts_with(|c: char| c.is_ascii_alphanumeric())
}

fn find_ignoring_case(text: &str, ascii: &str) -> Option<usize> {
    text.as_bytes()
        .windows(ascii.len())
        .position(|window| window.eq_ignore_ascii_case(ascii.as_bytes()))
}

/// Extracts the text of a PowerPoint or OpenDocument file.
pub async fn extract_archive(
    path: &str,
    mime_type: &str,
    context: ExtractionContext,
) -> Result<OfficeExtractionResult> {
    let started = std::time::Instant::now();
    let (path, mime_type) = (path.to_string(), mime_type.to_string());
    let text =
        tokio::task::spawn_blocking(move || text_of_archive(&path, &mime_type, &context)).await??;
    Ok(OfficeExtractionResult {
        confidence: 100.0, // Direct text extraction has perfect confidence
        processing_time_ms: started.elapsed().as_millis() as u64,
        word_count: text.split_whitespace().count(),
        text,
        extraction_method: "Slides and OpenDocument XML extraction".to_string(),
    })
}

/// The text of a PowerPoint or OpenDocument file. Blocking.
fn text_of_archive(path: &str, mime_type: &str, context: &ExtractionContext) -> Result<String> {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(path)?)?;
    if archive.len() > XmlOfficeExtractor::MAX_ZIP_ENTRIES {
        return Err(anyhow!(
            "ZIP archive contains too many entries ({})",
            archive.len()
        ));
    }
    let mut parts = Vec::new();
    for index in 0..archive.len() {
        let name = archive.by_index(index)?.name()?.into_owned();
        XmlOfficeExtractor::validate_zip_entry_name(&name)?;
        if let Some(order) = part_order(&name, mime_type) {
            parts.push((order, index));
        }
    }
    parts.sort_unstable();
    let mut text = String::new();
    for (_, index) in parts {
        let mut part = archive.by_index(index)?;
        text.push_str(&text_of_part(&mut part, context)?);
        text.push('\n');
    }
    let text = tidy(&text);
    if text.is_empty() {
        return Err(OfficeExtractionError::empty_document_error(path, "Office"));
    }
    Ok(text)
}

/// Where the text of an archive's entry goes: slides by number, each followed by its notes.
/// `None` when the entry holds none of the document's text.
fn part_order(name: &str, mime_type: &str) -> Option<(u32, u8)> {
    if mime_type != PPTX {
        return (name == "content.xml").then_some((0, 0));
    }
    let number = |prefix: &str| -> Option<u32> {
        name.strip_prefix(prefix)?
            .strip_suffix(".xml")?
            .parse()
            .ok()
    };
    number("ppt/slides/slide")
        .map(|n| (n, 0))
        .or_else(|| number("ppt/notesSlides/notesSlide").map(|n| (n, 1)))
}

fn text_of_part<R: Read>(part: &mut R, context: &ExtractionContext) -> Result<String> {
    let xml =
        XmlOfficeExtractor::read_zip_entry_safely(part, XmlOfficeExtractor::MAX_XML_SIZE, context)?;
    // Spaces at the ends of a run separate words, so nothing is trimmed here.
    let mut reader =
        crate::utils::xml_text::MergedTextReader::new(quick_xml::Reader::from_str(&xml));
    let (mut text, mut buf) = (String::new(), Vec::new());
    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Text(run) => text.push_str(&run.xml10_content()),
            Event::Empty(tag) => match tag.name().as_ref() {
                "a:br" | "text:line-break" => text.push('\n'),
                "text:s" => text.push(' '),
                "a:tab" | "text:tab" => text.push('\t'),
                _ => {}
            },
            Event::End(tag) => match tag.name().as_ref() {
                "a:p" | "text:p" | "text:h" | "table:table-row" => text.push('\n'),
                "table:table-cell" | "a:tc" => text.push('\t'),
                _ => {}
            },
            Event::Eof => return Ok(text),
            _ => {}
        }
        buf.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn text_in_any_dress_is_text() {
        for mime in [
            "text/markdown",
            "text/csv; charset=utf-8",
            "text/x-rust",
            "application/json",
        ] {
            assert!(is_text(mime), "{mime}");
        }
        for mime in [
            "text/rtf",
            "application/pdf",
            "image/svg+xml",
            "application/octet-stream",
        ] {
            assert!(!is_text(mime), "{mime}");
        }
    }

    #[test]
    fn text_is_decoded_whatever_wrote_it() {
        assert_eq!(decode("Tiền điện".as_bytes(), "text/csv"), "Tiền điện");
        assert_eq!(decode(b"\xEF\xBB\xBFa;b", "text/csv"), "a;b");
        let utf16: Vec<u8> = "\u{feff}Tiền"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(decode(&utf16, "text/plain"), "Tiền");
        assert_eq!(decode(b"caf\xE9", "text/plain"), "caf\u{fffd}");
    }

    #[test]
    fn a_cut_never_splits_a_character() {
        assert_eq!(cut("Tiền", 3), "Ti");
        assert_eq!(cut("Tiền", 100), "Tiền");
    }

    #[test]
    fn a_web_page_is_its_words() {
        let html = "<!DOCTYPE html><html><head><title>Hoá đơn</title><STYLE>p{a:b}</Style>\
                    <script>if (a < b) x()</script></head><body><p>Số <b>H</b>Đ&amp;1</p>\
                    <!-- <p>ẩn</p> --><blockquote>1 < 2</blockquote></body>";
        assert_eq!(
            decode(html.as_bytes(), "text/html"),
            "Hoá đơn\nSố HĐ&1\n1 < 2"
        );
        // Cut short, it neither fails nor runs on.
        assert_eq!(text_of_html("a<"), "a<");
        assert_eq!(text_of_html("a<p"), "a");
    }

    fn archive(entries: &[(&str, &str)]) -> tempfile::NamedTempFile {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut zip = zip::ZipWriter::new(file.reopen().unwrap());
        for (name, xml) in entries {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(xml.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        file
    }

    fn read(file: &tempfile::NamedTempFile, mime_type: &str) -> Result<String> {
        let context = ExtractionContext::new_with_file_info(1024 * 1024, 1024);
        text_of_archive(file.path().to_str().unwrap(), mime_type, &context)
    }

    #[test]
    fn slides_come_in_order_with_their_notes() {
        let slide = |text: &str| {
            format!("<p><a:p><a:r><a:t>{text} </a:t></a:r><a:r><a:t>x</a:t></a:r></a:p></p>")
        };
        let file = archive(&[
            ("ppt/slides/slide10.xml", &slide("mười")),
            ("ppt/slides/slide2.xml", &slide("hai")),
            ("ppt/notesSlides/notesSlide2.xml", &slide("ghi chú")),
            ("ppt/slideLayouts/slideLayout1.xml", &slide("mẫu")),
        ]);
        let text = read(&file, PPTX).unwrap();
        let words: Vec<_> = text.split_whitespace().collect();
        assert_eq!(words, ["hai", "x", "ghi", "chú", "x", "mười", "x"]);
    }

    #[test]
    fn open_documents_are_read_and_empty_ones_say_so() {
        let mime = "application/vnd.oasis.opendocument.text";
        let file = archive(&[
            ("mimetype", mime),
            (
                "content.xml",
                "<o><text:h>Biên bản</text:h><text:p>Bàn<text:s/>giao</text:p></o>",
            ),
        ]);
        assert_eq!(
            read(&file, mime)
                .unwrap()
                .split_whitespace()
                .collect::<Vec<_>>(),
            ["Biên", "bản", "Bàn", "giao"]
        );
        let empty = read(&archive(&[("content.xml", "<o/>")]), mime).unwrap_err();
        assert!(empty.to_string().contains("No text content found"));
    }
}
