//! Takes a message apart. A message comes from anybody, so nesting is followed only so far and
//! never by recursion that the message controls.

use std::borrow::Cow;

use mail_parser::decoders::quoted_printable::quoted_printable_decode;

use super::names;

/// How deep parts inside parts are looked into. Real messages stay below ten.
const MAX_DEPTH: usize = 30;

/// A `multipart` whose separator is not in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoBoundary;

/// A part that holds no further parts.
pub struct Part<'a> {
    headers: Vec<(String, &'a [u8])>,
    body: &'a [u8],
    pub mime_type: String,
    /// It stands beside a text in `multipart/related`, which is where the pictures of the text go.
    pub in_related: bool,
}

impl<'a> Part<'a> {
    /// The first header of this name, given in lower case.
    pub fn header(&self, name: &str) -> Option<&'a [u8]> {
        find(&self.headers, name)
    }

    pub fn disposition(&self) -> Option<&'a [u8]> {
        self.header("content-disposition")
    }

    pub fn is_marked_attachment(&self) -> bool {
        self.disposition()
            .is_some_and(|header| names::main_value(header) == "attachment")
    }

    pub fn is_message(&self) -> bool {
        matches!(self.mime_type.as_str(), "message/rfc822" | "message/global")
    }

    /// The bytes that were attached, and whether they are all there.
    pub fn content(&self) -> (Cow<'a, [u8]>, bool) {
        let encoding = self.header("content-transfer-encoding");
        match encoding.map(names::main_value).as_deref() {
            Some("base64") => {
                let (data, complete) = names::base64_bytes(self.body);
                (data.into(), complete)
            }
            Some("quoted-printable") => match quoted_printable_decode(self.body) {
                Some(data) => (data.into(), true),
                None => (self.body.into(), true),
            },
            _ => (self.body.into(), true),
        }
    }
}

fn find<'a>(headers: &[(String, &'a [u8])], name: &str) -> Option<&'a [u8]> {
    headers
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| *value)
}

/// Adds the parts of `raw`, a message or a part of one, to `parts` in their order.
pub fn split<'a>(raw: &'a [u8], parts: &mut Vec<Part<'a>>) -> Result<(), NoBoundary> {
    split_at_depth(raw, false, 0, parts)
}

fn split_at_depth<'a>(
    raw: &'a [u8],
    in_related: bool,
    depth: usize,
    parts: &mut Vec<Part<'a>>,
) -> Result<(), NoBoundary> {
    if depth > MAX_DEPTH {
        return Ok(());
    }
    let (headers, body) = headers(raw);
    let content_type = find(&headers, "content-type");
    let mime_type = content_type
        .map(names::main_value)
        .filter(|kind| kind.contains('/'))
        .unwrap_or_else(|| "text/plain".to_string());
    if !mime_type.starts_with("multipart/") {
        parts.push(Part {
            headers,
            body,
            mime_type,
            in_related,
        });
        return Ok(());
    }
    let boundary = content_type
        .and_then(|header| names::raw_parameter(header, "boundary"))
        .ok_or(NoBoundary)?;
    let inner = between(body, &boundary);
    if inner.is_empty() {
        return Err(NoBoundary);
    }
    let related = mime_type == "multipart/related";
    for part in inner {
        split_at_depth(part, related, depth + 1, parts)?;
    }
    Ok(())
}

/// The headers of a message or part, names in lower case and values as they stand, and the body
/// after them.
pub fn headers(raw: &[u8]) -> (Vec<(String, &[u8])>, &[u8]) {
    let mut found: Vec<(String, &[u8])> = Vec::new();
    let mut at = 0;
    while at < raw.len() {
        let end = end_of_header(raw, at);
        let line = &raw[at..end];
        at = end;
        if line.trim_ascii().is_empty() {
            break;
        }
        if let Some(colon) = line.iter().position(|b| *b == b':') {
            let name = String::from_utf8_lossy(&line[..colon]);
            found.push((
                name.trim().to_ascii_lowercase(),
                line[colon + 1..].trim_ascii(),
            ));
        }
    }
    (found, &raw[at..])
}

/// The end of the header that starts at `start`, with the lines that continue it.
fn end_of_header(raw: &[u8], start: usize) -> usize {
    let mut end = end_of_line(raw, start);
    let is_blank = raw[start..end].trim_ascii().is_empty();
    while !is_blank && matches!(raw.get(end), Some(b' ' | b'\t')) {
        end = end_of_line(raw, end);
    }
    end
}

fn end_of_line(raw: &[u8], start: usize) -> usize {
    raw[start..]
        .iter()
        .position(|b| *b == b'\n')
        .map_or(raw.len(), |at| start + at + 1)
}

/// What stands between the lines `--boundary`. The last part may lack its end.
fn between<'a>(body: &'a [u8], boundary: &[u8]) -> Vec<&'a [u8]> {
    let mut parts = Vec::new();
    let mut part_start = None;
    let mut at = 0;
    while at < body.len() {
        let end = end_of_line(body, at);
        if let Some(rest) = separator(&body[at..end], boundary) {
            if let Some(start) = part_start {
                parts.push(without_line_end(&body[start..at.max(start)]));
            }
            if rest.starts_with(b"--") {
                return parts;
            }
            part_start = Some(end);
        }
        at = end;
    }
    if let Some(start) = part_start {
        parts.push(&body[start..]);
    }
    parts
}

/// What follows the boundary when `line` is a separator.
fn separator<'a>(line: &'a [u8], boundary: &[u8]) -> Option<&'a [u8]> {
    let rest = line
        .strip_prefix(b"--")?
        .strip_prefix(boundary)?
        .trim_ascii_end();
    (rest.is_empty() || rest.starts_with(b"--")).then_some(rest)
}

fn without_line_end(part: &[u8]) -> &[u8] {
    let part = part.strip_suffix(b"\n").unwrap_or(part);
    part.strip_suffix(b"\r").unwrap_or(part)
}
