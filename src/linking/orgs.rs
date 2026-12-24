//! Names of organisations: a word for the kind ("Công ty", "UBND", "Trường") and what follows it
//! as long as it reads like a name.

use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use super::forms::OFFICES;
use super::persons::is_syllable;
use super::text::{norm, title_case, Text};

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("valid regex")
}

/// The words an organisation's name starts with.
const KIND: &str = r"(?x)(?:
    tong\ cong\ ty | cong\ ty | cty | cong\ ti | tap\ doan | ngan\ hang | quy\ tin\ dung
  | truong\ (?:dai\ hoc|cao\ dang|tieu\ hoc|trung\ hoc|thcs|thpt|mam\ non|mau\ giao|th\ |quoc\ te)
  | dai\ hoc | hoc\ vien | benh\ vien | phong\ kham
  | trung\ tam\ (?:y\ te|anh\ ngu|ngoai\ ngu|dang\ kiem|vien\ thong) | tram\ y\ te
  | uy\ ban\ nhan\ dan | ubnd | hoi\ dong\ nhan\ dan
  | so\ (?:y\ te|giao\ duc|ke\ hoach|tu\ phap|xay\ dung|tai\ nguyen|cong\ thuong|tai\ chinh|noi\ vu|giao\ thong|lao\ dong|nong\ nghiep|van\ hoa)
  | bo\ (?:giao\ duc|y\ te|cong\ an|tai\ chinh|tu\ phap|noi\ vu|xay\ dung|cong\ thuong|ke\ hoach|ngoai\ giao|quoc\ phong|giao\ thong)
  | cong\ an | chi\ cuc | cuc\ (?:thue|canh\ sat|quan\ ly|hai\ quan|dang\ kiem|thi\ hanh)
  | van\ phong\ (?:cong\ chung|luat\ su|dang\ ky|dai\ dien) | phong\ (?:dang\ ky|cong\ chung)
  | hop\ tac\ xa | htx | cua\ hang | sieu\ thi | nha\ hang | khach\ san
  | doanh\ nghiep\ tu\ nhan | dntn | ho\ kinh\ doanh | dien\ luc | buu\ dien | kho\ bac
  | bao\ hiem\ xa\ hoi | toa\ an | vien\ (?:nghien\ cuu|kiem\ sat|khoa\ hoc) | ban\ quan\ ly
  | nha\ thuoc | nha\ xuat\ ban)";
static START: LazyLock<Regex> =
    LazyLock::new(|| regex(&format!("(?:^|[^a-z])({KIND})(?:$|[^a-z])")));
static STARTS_WITH_KIND: LazyLock<Regex> = LazyLock::new(|| regex(&format!("^{KIND}(?:$|[^a-z])")));

/// Words that end a name when written small, as they are spelt.
const FUNCTION_WORDS: &str =
    "đã đang sẽ là do tại cho với thuộc trong ngoài khi thì mà hoặc của đến từ theo về có không \
     được bị này kia gần khỏi trước sau năm ngày lương cấp ký làm số ở vừa đồng cộng gồm một hai \
     ba các những mỗi rất cùng báo và chuyển kính hiện kể hỏi thông tôi chịu gửi nộp trả thanh cam \
     xác thuê bán mua giao nhận phụ phải nên để như nhưng hay khen tặng trao";
/// Words of two syllables in names of companies whose second looks like one of the above when
/// the accents are missing.
const COMPOUNDS: [&str; 14] = [
    "bao bi",
    "co khi",
    "bao ve",
    "thiet bi",
    "dien tu",
    "dau tu",
    "khong khi",
    "cong cu",
    "tien te",
    "dau khi",
    "quoc te",
    "nong co",
    "dai ly",
    "ca phe",
];
static PLAIN_FUNCTION_WORDS: LazyLock<Vec<String>> =
    LazyLock::new(|| FUNCTION_WORDS.split_whitespace().map(norm).collect());

/// Whether a small word ends a name. Written with its accents it must be the word itself: "bì"
/// is not "bị".
fn ends_name(text: &Text, before: &str, piece: &Piece) -> bool {
    if COMPOUNDS.contains(&format!("{before} {}", piece.word).as_str()) {
        return false;
    }
    let printed = text.words(piece.span.start, piece.span.end).to_lowercase();
    if printed.is_ascii() {
        PLAIN_FUNCTION_WORDS.iter().any(|w| w == piece.word)
    } else {
        FUNCTION_WORDS
            .split_whitespace()
            .any(|w| printed.trim_matches(|c: char| !c.is_alphanumeric()) == w)
    }
}
/// Small words that belong to a name.
const JOINING: &str =
    " va tinh xa phuong quan huyen thanh pho thi tran du an tu nhan trach nhiem huu han mot vien co \
     phan thuong mai ";

/// Where a label begins that was printed right after the name.
static LABEL: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"[ ,(](?:ma so|mst|dia chi|dien thoai|so tai khoan|so tk|chuc vu|dai dien|tran trong|viet bang|viet tat|xac nhan|dt:|tel|fax|thong bao|ky ket|ma nv|kinh bao|website|email|hotline|thoi han|ke tu ngay)",
    )
});
/// A form's heading rather than one organisation.
static GENERIC: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"^(?:cong ty (?:tnhh|co phan|trach nhiem huu han|cp)?(?: (?:mot|hai|mtv|thanh vien|tro len|1|2|tv))*|phong dang ky(?: kinh doanh)?|cong an|bo cong an|ngan hang(?: tmcp)?|bao hiem xa hoi|uy ban nhan dan|ubnd|van phong cong chung|cua hang|benh vien|cong ty (?:toi|chung toi|bao hiem))$",
    )
});

fn listed(words: &str, word: &str) -> bool {
    words.split_whitespace().any(|w| w == word)
}

struct Piece<'t> {
    span: Range<usize>,
    /// The word without the signs around it.
    word: &'t str,
}

/// The words after `from` on its line, up to a gap that parts columns.
fn pieces<'t>(text: &'t Text, from: usize, end: usize) -> Vec<Piece<'t>> {
    let bytes = text.plain.as_bytes();
    let mut pieces = Vec::new();
    let mut at = from;
    while at < end {
        let gap = at;
        while at < end && bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        if at - gap >= 3 || at == end {
            break;
        }
        let start = at;
        while at < end && !bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        pieces.push(Piece {
            span: start..at,
            word: text.plain[start..at]
                .trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '&'),
        });
    }
    pieces
}

/// How far a name goes that starts at `start` with the word for its kind ending at `from`.
fn name_end(text: &Text, start: usize, from: usize, line_end: usize) -> usize {
    let pieces = pieces(text, from, line_end);
    // "UBND phường An Khê" is not written in capitals throughout.
    let capitals =
        all_upper(text, &(start..from)) && pieces.first().is_some_and(|p| all_upper(text, &p.span));
    let mut end = from;
    let mut small = 0;
    // Where the name would end if nothing but small words follows.
    let mut settled = from;
    for (i, piece) in pieces.iter().enumerate() {
        let next = pieces.get(i + 1);
        let printed = &text.plain[piece.span.clone()];
        if printed == "-" {
            let branch = next.is_some_and(|n| matches!(n.word, "chi" | "cn" | "phong" | "pgd"));
            if branch {
                end = piece.span.end;
                continue;
            }
            break;
        }
        if printed.starts_with('(') || piece.word.is_empty() && printed != "&" {
            break;
        }
        let first = text.plain[piece.span.clone()]
            .find(|c: char| c.is_ascii_alphanumeric())
            .map_or(piece.span.start, |i| piece.span.start + i);
        let capital = text.upper(first) || text.plain.as_bytes()[first].is_ascii_digit();
        if piece.word == "va" {
            // Of a list ("A và B"), only what is one name.
            let rest = next.map_or("", |n| &text.plain[n.span.start..line_end]);
            let more = next.is_some_and(|n| text.upper(n.span.start));
            if !more || STARTS_WITH_KIND.is_match(rest) {
                break;
            }
        } else if capital {
            if capitals && !all_upper(text, &piece.span) {
                break;
            }
            small = 0;
        } else {
            if small == 1 {
                settled = end;
            }
            let joins = match piece.word {
                "co" => next.is_some_and(|n| n.word == "phan"),
                "thanh" | "tu" => next.is_some(),
                word => listed(JOINING, word),
            };
            if !joins {
                // The second syllable of a word such as "Phụ sản".
                let before = i.checked_sub(1).map_or("", |i| pieces[i].word);
                if capitals
                    || ends_name(text, before, piece)
                    || !is_syllable(piece.word)
                    || small >= 3
                {
                    break;
                }
            }
            small += 1;
        }
        end = piece.span.end;
        let last = text.plain.as_bytes()[end - 1];
        if matches!(last, b',' | b';' | b':' | b'.') && !matches!(printed, "tp." | "cp." | "mtv.") {
            break;
        }
    }
    if small >= 2 && settled > from {
        settled
    } else {
        end
    }
}

fn all_upper(text: &Text, span: &Range<usize>) -> bool {
    span.clone().all(|i| !text.letter(i) || text.upper(i))
}

/// Every name of an organisation, in the order of the text.
pub fn find(text: &Text) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(m) = START.captures_at(&text.plain, at).and_then(|c| c.get(1)) {
        let (start, kind_end) = (m.start(), m.end());
        at = kind_end;
        let line_end = text.line(start).1;
        if kind_end > line_end {
            continue;
        }
        let mut end = name_end(text, start, kind_end, line_end);
        if let Some(label) = LABEL.find(&text.plain[kind_end..end]) {
            end = kind_end + label.start();
        }
        end = start
            + text.plain[start..end]
                .trim_end_matches(|c: char| !c.is_ascii_alphanumeric())
                .len();
        let plain = &text.plain[start..end];
        let written = (kind_end..end).any(|i| text.upper(i));
        if end > kind_end + 1 && written && !GENERIC.is_match(plain) {
            found.push(start..end);
            at = end;
        }
    }
    found
}

/// Short forms and what they stand for.
const SHORT: [(&str, &str); 14] = [
    ("cty", "cong ty"),
    ("cong ti", "cong ty"),
    ("cp", "co phan"),
    ("ctcp", "cong ty co phan"),
    ("tnhh", "trach nhiem huu han"),
    ("mtv", "mot thanh vien"),
    ("1tv", "mot thanh vien"),
    ("tm", "thuong mai"),
    ("dv", "dich vu"),
    ("sx", "san xuat"),
    ("xd", "xay dung"),
    ("cn", "chi nhanh"),
    ("htx", "hop tac xa"),
    ("nh", "ngan hang"),
];
const MORE_SHORT: [(&str, &str); 6] = [
    ("ubnd", "uy ban nhan dan"),
    ("tmcp", "thuong mai co phan"),
    ("dntn", "doanh nghiep tu nhan"),
    ("tp", "thanh pho"),
    ("bv", "benh vien"),
    ("vpcc", "van phong cong chung"),
];

/// What two names of one organisation have in common: short forms written out, signs and "và"
/// left out.
pub fn key(name: &str) -> String {
    let plain = norm(name);
    let words = plain
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty() && *w != "va");
    let long = |w: &str| {
        let forms = SHORT.iter().chain(&MORE_SHORT);
        let found = forms.clone().find(|(short, _)| *short == w);
        found.map_or_else(|| w.to_string(), |(_, long)| (*long).to_string())
    };
    words
        .map(long)
        .collect::<Vec<_>>()
        .join(" ")
        .replace("cong ti ", "cong ty ")
}

/// How to write a name printed in capitals: "Công ty Cổ phần Sao Mai".
pub fn display(name: &str) -> String {
    if name.chars().any(char::is_lowercase) {
        return name.to_string();
    }
    let known = |(_, office): &&(&str, &str)| norm(office) == norm(name);
    if let Some((_, office)) = OFFICES.iter().find(known) {
        return (*office).to_string();
    }
    const KEPT: [&str; 14] = [
        "TNHH", "MTV", "CP", "TMCP", "UBND", "HTX", "THPT", "THCS", "DNTN", "TP", "TM", "DV", "XD",
        "CTCP",
    ];
    // Of a common word only the first syllable has a capital: "Công ty", "Cổ phần", "Cơ khí".
    const PHRASES: [&str; 64] = [
        "tong cong ty",
        "cong ty",
        "co phan",
        "trach nhiem huu han",
        "mot thanh vien",
        "ngan hang",
        "thuong mai",
        "uy ban nhan dan",
        "hoi dong nhan dan",
        "van phong",
        "cong chung",
        "luat su",
        "benh vien",
        "da khoa",
        "phu san",
        "huu nghi",
        "truong",
        "tieu hoc",
        "trung hoc co so",
        "trung hoc pho thong",
        "dai hoc",
        "tram y te",
        "cua hang",
        "nha thuoc",
        "hop tac xa",
        "doanh nghiep tu nhan",
        "xay dung",
        "dich vu",
        "chi nhanh",
        "dien luc",
        "co khi",
        "dong tau",
        "dau tu",
        "ke hoach",
        "giao duc",
        "dao tao",
        "tu phap",
        "tai chinh",
        "van tai",
        "thuy san",
        "nong nghiep",
        "san xuat",
        "xuat nhap khau",
        "bao hiem xa hoi",
        "cong an",
        "vat lieu",
        "thiet bi",
        "nuoc sach",
        "chinh phu",
        "thu tuong",
        "quoc hoi",
        "uy ban",
        "thuong vu",
        "nha nuoc",
        "noi vu",
        "y te",
        "van hoa",
        "the thao",
        "du lich",
        "quoc phong",
        "ngoai giao",
        "khoa hoc",
        "cong nghe",
        "moi truong",
    ];
    // What a place is, and "và", are written small.
    const SMALL: [&str; 8] = [
        "va",
        "phuong",
        "xa",
        "quan",
        "huyen",
        "tinh",
        "thanh pho",
        "thi tran",
    ];
    let words: Vec<&str> = name.split(' ').collect();
    let plain: Vec<String> = words.iter().map(|w| norm(w)).collect();
    let longest = |phrases: &[&str], at: usize| -> usize {
        let fits = |p: &&str| {
            let phrase = p.split(' ');
            phrase.clone().count() <= plain.len() - at
                && phrase.zip(&plain[at..]).all(|(a, b)| a == b)
        };
        let lengths = phrases
            .iter()
            .filter(|p| fits(p))
            .map(|p| p.split(' ').count());
        lengths.max().unwrap_or(0)
    };
    let mut written = Vec::new();
    let mut at = 0;
    while at < words.len() {
        let small = if at == 0 { 0 } else { longest(&SMALL, at) };
        let common = longest(&PHRASES, at);
        if small > common {
            written.extend(words[at..at + small].iter().map(|w| w.to_lowercase()));
            at += small;
            continue;
        }
        let first = words[at];
        written.push(if KEPT.contains(&first) {
            first.into()
        } else {
            title_case(first)
        });
        let rest = &words[at + 1..at + common.max(1)];
        written.extend(rest.iter().map(|w| w.to_lowercase()));
        at += common.max(1);
    }
    written.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(raw: &str) -> Vec<String> {
        let text = Text::new(raw);
        find(&text)
            .iter()
            .map(|s| text.words(s.start, s.end))
            .collect()
    }

    #[test]
    fn a_name_ends_at_a_label_a_sign_or_a_small_word() {
        for (text, expected) in [
            (
                "Công ty Cổ phần Sao Mai, MST 0101",
                "Công ty Cổ phần Sao Mai",
            ),
            (
                "em làm ở Bệnh viện Phụ sản Đông Hưng được hai năm",
                "Bệnh viện Phụ sản Đông Hưng",
            ),
            ("CÔNG TY TNHH MÂY XANH Địa chỉ: 12", "CÔNG TY TNHH MÂY XANH"),
            ("cho Cty TNHH An Bình là bên thuê", "Cty TNHH An Bình"),
            ("UBND phường An Khê", "UBND phường An Khê"),
            (
                "Hiệu trưởng Trường THCS Sao Mai khen tặng",
                "Trường THCS Sao Mai",
            ),
            (
                "ký với Công ty Dược Lâm Viên và Công ty Sữa",
                "Công ty Dược Lâm Viên",
            ),
        ] {
            assert_eq!(names(text)[0], expected, "{text}");
        }
        assert!(names("công ty chúng tôi, Công ty Cổ phần").is_empty());
    }

    #[test]
    fn short_and_long_forms_are_one_organisation() {
        let long = key("Công ty Trách nhiệm hữu hạn Thương mại và Dịch vụ An Bình");
        assert_eq!(key("CTY TNHH TM & DV An Bình"), long);
        assert_ne!(key("Cty CP An Bình"), long);
    }

    #[test]
    fn capitals_are_written_as_usual() {
        assert_eq!(
            display("CÔNG TY CỔ PHẦN DƯỢC LÂM VIÊN"),
            "Công ty Cổ phần Dược Lâm Viên"
        );
        assert_eq!(display("UBND PHƯỜNG AN KHÊ"), "UBND phường An Khê");
        assert_eq!(
            display("SỞ KẾ HOẠCH VÀ ĐẦU TƯ THÀNH PHỐ HẢI PHÒNG"),
            "Sở Kế hoạch và Đầu tư thành phố Hải Phòng"
        );
        assert_eq!(
            display("CÔNG TY TNHH CƠ KHÍ THỊNH PHÁT"),
            "Công ty TNHH Cơ khí Thịnh Phát"
        );
        assert_eq!(display("Công ty ABC"), "Công ty ABC");
        assert_eq!(display("BỘ CÔNG THƯƠNG"), "Bộ Công Thương");
        assert_eq!(display("SỞ VĂN HÓA VÀ THỂ THAO"), "Sở Văn hóa và Thể thao");
        assert_eq!(
            display("ỦY BAN THƯỜNG VỤ QUỐC HỘI"),
            "Ủy ban Thường vụ Quốc hội"
        );
    }
}
