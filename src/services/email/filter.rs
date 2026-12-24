//! Which messages and which attachments of a mailbox are wanted.

use crate::models::EmailSourceConfig;
use crate::utils::accents::folded;

use super::message::{Attachment, MessageInfo};

/// Why an attachment is left where it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftOut {
    /// A picture the text shows.
    ShownInText,
    SmallPicture,
    /// The name does not match, or matches a pattern to leave out.
    Name,
    /// Not a type of file the library takes.
    FileType,
    TooLarge,
}

/// The filters of a source together with what the library takes from anybody.
#[derive(Debug, Clone)]
pub struct EmailFilter {
    from: Vec<String>,
    subject: Vec<String>,
    take: Vec<String>,
    leave: Vec<String>,
    min_picture_bytes: usize,
    pictures_in_text: bool,
    extensions: Vec<String>,
    max_bytes: u64,
}

fn plain(text: &str) -> String {
    text.trim().chars().flat_map(folded).collect()
}

fn plain_list(texts: &[String]) -> Vec<String> {
    texts
        .iter()
        .map(|text| plain(text))
        .filter(|text| !text.is_empty())
        .collect()
}

impl EmailFilter {
    pub fn new(config: &EmailSourceConfig, extensions: Vec<String>, max_bytes: u64) -> Self {
        Self {
            from: plain_list(&config.from_contains),
            subject: plain_list(&config.subject_contains),
            take: plain_list(&config.file_patterns),
            leave: plain_list(&config.exclude_patterns),
            min_picture_bytes: usize::try_from(config.min_image_kb).unwrap_or(0) * 1024,
            pictures_in_text: config.inline_images,
            extensions,
            max_bytes,
        }
    }

    /// The message comes from one of the wanted senders and speaks of one of the wanted subjects.
    pub fn wants_message(&self, info: &MessageInfo) -> bool {
        let contains = |wanted: &[String], text: &str| {
            wanted.is_empty() || wanted.iter().any(|part| text.contains(part))
        };
        let sender = plain(&format!("{} <{}>", info.from_name, info.from_address));
        contains(&self.from, &sender) && contains(&self.subject, &plain(&info.subject))
    }

    pub fn check(&self, attachment: &Attachment) -> Result<(), LeftOut> {
        if attachment.shown_in_text && !self.pictures_in_text {
            return Err(LeftOut::ShownInText);
        }
        if attachment.is_picture() && attachment.data.len() < self.min_picture_bytes {
            return Err(LeftOut::SmallPicture);
        }
        let name = plain(&attachment.name);
        let matches = |patterns: &[String]| patterns.iter().any(|p| matches_pattern(p, &name));
        if matches(&self.leave) || !(self.take.is_empty() || matches(&self.take)) {
            return Err(LeftOut::Name);
        }
        let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
        if !self.extensions.iter().any(|known| known == extension) {
            return Err(LeftOut::FileType);
        }
        if attachment.data.len() as u64 > self.max_bytes {
            return Err(LeftOut::TooLarge);
        }
        Ok(())
    }
}

/// `*` stands for any characters, `?` for one.
fn matches_pattern(pattern: &str, name: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let name: Vec<char> = name.chars().collect();
    let (mut p, mut n) = (0, 0);
    // Where to go on from when the last star has to stand for one character more.
    let mut retry: Option<(usize, usize)> = None;
    while n < name.len() {
        match pattern.get(p) {
            Some('*') => {
                retry = Some((p + 1, n));
                p += 1;
            }
            Some(c) if *c == '?' || *c == name[n] => {
                p += 1;
                n += 1;
            }
            _ => match retry {
                Some((after_star, taken)) => {
                    p = after_star;
                    n = taken + 1;
                    retry = Some((after_star, n));
                }
                None => return false,
            },
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filter(change: impl FnOnce(&mut EmailSourceConfig)) -> EmailFilter {
        let mut config = EmailSourceConfig::default();
        change(&mut config);
        EmailFilter::new(
            &config,
            vec!["pdf".into(), "xml".into(), "jpg".into()],
            100_000,
        )
    }

    fn list(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    fn file(name: &str, mime_type: &str, size: usize) -> Attachment {
        Attachment {
            name: name.into(),
            mime_type: mime_type.into(),
            data: vec![b'x'; size],
            shown_in_text: false,
            complete: true,
        }
    }

    #[test]
    fn patterns() {
        for (pattern, name, expected) in [
            ("*.pdf", "a.pdf", true),
            ("*.pdf", "a.pdf.exe", false),
            ("*hoa*don*", "x hoa y don z", true),
            ("hoa*don", "hoa don cu", false),
            ("a?c", "abc", true),
            ("a?c", "ac", false),
            ("*", "", true),
            ("", "a", false),
            ("**.p*f", "aa.pp.pf", true),
        ] {
            assert_eq!(matches_pattern(pattern, name), expected, "{pattern} {name}");
        }
    }

    #[test]
    fn senders_and_subjects_match_without_accents() {
        let info = MessageInfo {
            from_name: "Điện lực Hà Nội".into(),
            from_address: "HoaDon@evn.example.com".into(),
            subject: "Hóa đơn tiền điện tháng 12".into(),
            ..Default::default()
        };
        assert!(filter(|_| ()).wants_message(&info));
        assert!(filter(|c| c.from_contains = list(&["bank", "dien luc"])).wants_message(&info));
        assert!(filter(|c| c.from_contains = list(&["hoadon@evn"])).wants_message(&info));
        assert!(!filter(|c| c.from_contains = list(&["bank"])).wants_message(&info));
        let both = |subject: &str| {
            filter(|c| {
                c.from_contains = list(&["evn"]);
                c.subject_contains = list(&[subject]);
            })
        };
        assert!(both("HOÁ ĐƠN").wants_message(&info));
        assert!(!both("sao kê").wants_message(&info));
        assert!(filter(|c| c.from_contains = list(&["  "])).wants_message(&info));
    }

    #[test]
    fn files_are_taken_by_name() {
        let wanted = filter(|c| {
            c.file_patterns = list(&["*.pdf", "*.XML"]);
            c.exclude_patterns = list(&["quảng cáo*"]);
        });
        assert_eq!(
            wanted.check(&file("Hóa đơn.PDF", "application/pdf", 9)),
            Ok(())
        );
        assert_eq!(wanted.check(&file("a.xml", "text/xml", 9)), Ok(()));
        assert_eq!(
            wanted.check(&file("a.jpg", "image/jpeg", 90_000)),
            Err(LeftOut::Name)
        );
        assert_eq!(
            wanted.check(&file("Quang Cao 1.pdf", "application/pdf", 9)),
            Err(LeftOut::Name)
        );
    }

    #[test]
    fn the_limits_of_an_upload_count_here_too() {
        let all = filter(|_| ());
        assert_eq!(
            all.check(&file("a.zip", "application/zip", 9)),
            Err(LeftOut::FileType)
        );
        assert_eq!(
            all.check(&file("a", "application/pdf", 9)),
            Err(LeftOut::FileType)
        );
        assert_eq!(
            all.check(&file("a.pdf", "application/pdf", 100_000)),
            Ok(())
        );
        assert_eq!(
            all.check(&file("a.pdf", "application/pdf", 100_001)),
            Err(LeftOut::TooLarge)
        );
    }

    #[test]
    fn logos_and_small_pictures_stay_in_the_message() {
        let mut picture = file("logo.jpg", "image/jpeg", 50 * 1024);
        assert_eq!(filter(|_| ()).check(&picture), Ok(()));
        picture.shown_in_text = true;
        assert_eq!(filter(|_| ()).check(&picture), Err(LeftOut::ShownInText));
        assert_eq!(filter(|c| c.inline_images = true).check(&picture), Ok(()));
        let small = file("icon.jpg", "image/jpeg", 5 * 1024);
        assert_eq!(filter(|_| ()).check(&small), Err(LeftOut::SmallPicture));
        assert_eq!(filter(|c| c.min_image_kb = 0).check(&small), Ok(()));
    }
}
