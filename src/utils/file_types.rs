//! The types of file Readur keeps, by extension.

const UNKNOWN: &str = "application/octet-stream";

/// What the server reads the text or the picture of.
pub const READABLE: &[(&str, &str)] = &[
    ("pdf", "application/pdf"),
    ("doc", "application/msword"),
    (
        "docx",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    ),
    (
        "xlsx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    ),
    (
        "pptx",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    ),
    ("odt", "application/vnd.oasis.opendocument.text"),
    ("ods", "application/vnd.oasis.opendocument.spreadsheet"),
    ("odp", "application/vnd.oasis.opendocument.presentation"),
    ("txt", "text/plain"),
    ("md", "text/markdown"),
    ("csv", "text/csv"),
    ("html", "text/html"),
    ("htm", "text/html"),
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("webp", "image/webp"),
    ("gif", "image/gif"),
    ("bmp", "image/bmp"),
    ("tif", "image/tiff"),
    ("tiff", "image/tiff"),
    ("heic", "image/heic"),
    ("heif", "image/heif"),
];

/// Kept as well: old formats with little or no text found in them, and data rather than documents.
const OTHERS: &[(&str, &str)] = &[
    ("rtf", "application/rtf"),
    ("xls", "application/vnd.ms-excel"),
    ("ppt", "application/vnd.ms-powerpoint"),
    ("json", "application/json"),
    ("xml", "application/xml"),
    ("yaml", "application/yaml"),
    ("yml", "application/yaml"),
];

/// The MIME type of files with this extension, given in lower case without its dot.
pub fn mime_type_of(extension: &str) -> &'static str {
    let mut known = READABLE.iter().chain(OTHERS);
    known
        .find(|(ext, _)| *ext == extension)
        .map_or(UNKNOWN, |(_, mime)| mime)
}

/// Whether this extension, in lower case without its dot, is one of the types above.
pub fn is_known(extension: &str) -> bool {
    mime_type_of(extension) != UNKNOWN
}

/// The extension files of this MIME type usually have, for a file that came without one.
pub fn extension_of(mime_type: &str) -> Option<&'static str> {
    let mime_type = match mime_type {
        "image/jpg" | "image/pjpeg" => "image/jpeg",
        "text/xml" => "application/xml",
        "application/x-pdf" => "application/pdf",
        other => other,
    };
    if mime_type == "image/jpeg" {
        return Some("jpg");
    }
    let mut known = READABLE.iter().chain(OTHERS);
    known
        .find(|(_, mime)| *mime == mime_type)
        .map(|(ext, _)| *ext)
}

/// The extensions a person may upload: every known one, and those the server was told to import
/// from watch folders.
pub fn uploadable(imported: &[String]) -> Vec<String> {
    let known = READABLE.iter().chain(OTHERS).map(|(ext, _)| *ext);
    let mut all: Vec<String> = known.map(str::to_string).collect();
    let more = imported.iter().filter(|ext| !ext.is_empty());
    for ext in more {
        if !all.contains(ext) {
            all.push(ext.clone());
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ocr::text_formats;

    #[test]
    fn what_is_called_readable_is_read() {
        for (ext, mime) in READABLE {
            let read = text_formats::is_text(mime)
                || text_formats::is_slides_or_open_document(mime)
                || mime.starts_with("image/")
                || ["pdf", "doc", "docx", "xlsx"].contains(ext);
            assert!(read, "{ext}");
        }
    }

    #[test]
    fn an_unknown_extension_is_just_bytes() {
        assert_eq!(mime_type_of("heic"), "image/heic");
        assert_eq!(mime_type_of("xls"), "application/vnd.ms-excel");
        assert_eq!(mime_type_of("exe"), UNKNOWN);
    }

    #[test]
    fn the_types_of_watch_folders_can_be_uploaded_too() {
        let all = uploadable(&["pdf".into(), "epub".into(), "".into()]);
        assert_eq!(all.len(), READABLE.len() + OTHERS.len() + 1);
        assert!(all.contains(&"xlsx".into()) && all.contains(&"epub".into()));
    }
}
