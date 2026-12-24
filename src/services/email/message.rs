//! What an e-mail carries: who sent it, and the files in it.

use std::borrow::Cow;

use chrono::{DateTime, Utc};
use mail_parser::{Header, HeaderName, Message, MessageParser};

use super::mime::{self, Part};
use super::names;

/// How deep messages inside messages are looked into.
const MAX_FORWARDED: usize = 10;

/// What the message says about itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MessageInfo {
    pub from_name: String,
    pub from_address: String,
    pub subject: String,
    pub date: Option<DateTime<Utc>>,
    /// Without its angle brackets.
    pub message_id: Option<String>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Attachment {
    pub name: String,
    pub mime_type: String,
    pub data: Vec<u8>,
    /// A picture the text of the message shows, such as a logo in a signature.
    pub shown_in_text: bool,
    /// False when the end of the file is missing.
    pub complete: bool,
}

/// Leaves out the content, which must not reach a log.
impl std::fmt::Debug for Attachment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Attachment")
            .field("mime_type", &self.mime_type)
            .field("size", &self.data.len())
            .field("shown_in_text", &self.shown_in_text)
            .field("complete", &self.complete)
            .finish_non_exhaustive()
    }
}

impl Attachment {
    pub fn is_picture(&self) -> bool {
        self.mime_type.starts_with("image/")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MessageError {
    #[error("The message has no headers")]
    NoHeaders,
    #[error("The parts of the message cannot be told apart: its separator is missing")]
    NoBoundary,
}

/// Reads only the headers, given as `BODY[HEADER]` or the start of a message.
pub fn read_info(raw: &[u8]) -> MessageInfo {
    MessageParser::default()
        .parse_headers(raw)
        .map(|message| info_of(&message))
        .unwrap_or_default()
}

/// The files in a message, those of forwarded messages included.
pub fn read_attachments(raw: &[u8]) -> Result<Vec<Attachment>, MessageError> {
    if mime::headers(raw).0.is_empty() {
        return Err(MessageError::NoHeaders);
    }
    let mut found = Vec::new();
    collect(raw, 0, &mut found)?;
    Ok(found)
}

fn collect(raw: &[u8], depth: usize, found: &mut Vec<Attachment>) -> Result<(), MessageError> {
    let mut parts = Vec::new();
    mime::split(raw, &mut parts).map_err(|_| MessageError::NoBoundary)?;
    let charset = charset_of(&parts);
    let shown = pictures_in_text(&parts);
    for part in &parts {
        if part.is_message() {
            if depth < MAX_FORWARDED {
                collect(&part.content().0, depth + 1, found)?;
            }
            continue;
        }
        if !is_attachment(part) {
            continue;
        }
        let (data, complete) = part.content();
        if data.is_empty() {
            continue;
        }
        let given = given_name(part, charset.as_deref());
        found.push(Attachment {
            name: names::file_name(given.as_deref(), &part.mime_type, &data),
            shown_in_text: is_shown(part, &shown),
            mime_type: part.mime_type.clone(),
            data: data.into_owned(),
            complete,
        });
    }
    Ok(())
}

fn is_attachment(part: &Part<'_>) -> bool {
    if !part.mime_type.starts_with("text/") || part.is_marked_attachment() {
        return true;
    }
    // A text with a file name of its own is a file, wherever the sender wants it shown.
    part.disposition()
        .and_then(|header| names::parameter(header, "filename", None))
        .is_some()
}

fn given_name(part: &Part<'_>, charset: Option<&str>) -> Option<String> {
    let named = |header: Option<&[u8]>, name: &str| {
        header.and_then(|header| names::parameter(header, name, charset))
    };
    named(part.disposition(), "filename").or_else(|| named(part.header("content-type"), "name"))
}

fn is_shown(part: &Part<'_>, shown: &[String]) -> bool {
    let Some(id) = part.header("content-id") else {
        return false;
    };
    let id = String::from_utf8_lossy(id).to_ascii_lowercase();
    let id = id.trim().trim_matches(['<', '>']);
    part.mime_type.starts_with("image/")
        && (shown.iter().any(|shown| shown == id)
            || (part.in_related && !part.is_marked_attachment()))
}

/// The charset of the first text of the message, for names that do not say theirs.
fn charset_of(parts: &[Part<'_>]) -> Option<String> {
    parts
        .iter()
        .filter_map(|part| part.header("content-type"))
        .find_map(|header| names::parameter(header, "charset", None))
}

/// The IDs of pictures the HTML text refers to as `cid:…`, in lower case.
fn pictures_in_text(parts: &[Part<'_>]) -> Vec<String> {
    parts
        .iter()
        .filter(|part| part.mime_type == "text/html" && !part.is_marked_attachment())
        .flat_map(|part| cids(&String::from_utf8_lossy(&part.content().0)))
        .collect()
}

fn cids(html: &str) -> Vec<String> {
    let html = html.to_ascii_lowercase();
    html.split("cid:")
        .skip(1)
        .filter_map(|after| after.split(['"', '\'', ')', '>', ' ', '&']).next())
        .map(|id| {
            urlencoding::decode(id)
                .map(Cow::into_owned)
                .unwrap_or_else(|_| id.to_string())
        })
        .collect()
}

fn info_of(message: &Message<'_>) -> MessageInfo {
    let raw = &message.raw_message;
    let charset = message
        .headers()
        .iter()
        .find(|header| header.name == HeaderName::ContentType)
        .and_then(|header| names::parameter(raw_value(header, raw), "charset", None));
    let sender = message.from().and_then(|from| from.first());
    let text = |name: HeaderName| {
        message
            .headers()
            .iter()
            .rev()
            .find(|header| header.name == name)
            .map(|header| names::header_text(raw_value(header, raw), charset.as_deref()))
            .unwrap_or_default()
    };
    let from_address = sender.and_then(|s| s.address()).unwrap_or_default().trim();
    let from_name = display_name(&text(HeaderName::From), from_address);
    MessageInfo {
        from_name,
        from_address: from_address.to_string(),
        subject: text(HeaderName::Subject),
        date: message
            .date()
            .and_then(|date| DateTime::from_timestamp(date.to_timestamp(), 0)),
        message_id: message
            .message_id()
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .map(str::to_string),
    }
}

/// The name in `"Công ty ABC" <billing@example.com>`, empty when there is only an address.
fn display_name(from: &str, address: &str) -> String {
    let name = match from.rfind('<') {
        Some(at) => &from[..at],
        None => from,
    };
    let name = name.trim().trim_matches('"').trim().replace("\\\"", "\"");
    if name == address {
        String::new()
    } else {
        name
    }
}

fn raw_value<'a>(header: &Header<'_>, raw: &'a [u8]) -> &'a [u8] {
    raw.get(header.offset_start() as usize..header.offset_end() as usize)
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "message_tests.rs"]
mod tests;
