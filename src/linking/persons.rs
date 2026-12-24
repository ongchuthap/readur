//! Names of people in a Vietnamese text, found by what they are made of and what stands around
//! them. Each clue adds to a score; a name is taken from [`ENOUGH`] up.

use std::collections::HashSet;
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use super::text::Text;

/// The score a run of words needs to be taken for a name.
const ENOUGH: f32 = 4.5;
/// How many lines above a name can hold the box it is the signature of.
const SIGNATURE_LINES: usize = 4;

/// A person's name in a text, in units of [`Text`].
#[derive(Debug, Clone, PartialEq)]
pub struct Person {
    pub span: Range<usize>,
    pub score: f32,
}

static FAMILY: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    "nguyen tran le pham hoang huynh phan vu vo dang bui do ho ngo duong ly dao doan vuong trinh \
     truong dinh lam phung mai to ha tang luong luu thai chau quach tong ta kieu cao than la ninh \
     mac lai khuc vi luc lu trieu diep tu hua thach dam nghiem quan ung ton cung bach au doi khuat \
     phi chu ong nong giang tiet kim khong uong vien che kha kien ke khau khuong khieu lieu lo loi \
     luyen ma man mao mau mong nghe ngac nhan nhu ngu nham ngan ngon ngoc nhiep on pho phu phuong \
     sam si su tao te thi thieu thinh thuy tieu tich tran trang trung tuan tuong uat van vong xa \
     yen ybanh hau hong dong dau danh cam can cat chong cu cuu bang bien canh lang hinh hy hac han \
     hang ngoan ca cap giap dieu duu gian khoa so sung thang tham tho thuong thu ut"
        .split_whitespace()
        .collect()
});
/// The names most people have.
static COMMON: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    "nguyen tran le pham hoang huynh phan vu vo dang bui do ho ngo duong ly"
        .split_whitespace()
        .collect()
});

/// Ways to address somebody, which are written with a capital at the start of a line. Without
/// accents "Chau" and "Di" are more often names.
const ADDRESS: [&str; 25] = [
    "ông", "bà", "anh", "chị", "cô", "chú", "bác", "em", "thầy", "cụ", "cậu", "dì", "cháu", "ong",
    "ba", "chi", "co", "chu", "bac", "thay", "cu", "cau", "kính", "gửi", "hộ",
];

/// Words of offices that are family names but for their tone: "Vụ" is not "Vũ".
const OF_AN_OFFICE: [&str; 13] = [
    "bộ",
    "tổ",
    "vụ",
    "sở",
    "tổng",
    "trưởng",
    "trường",
    "phòng",
    "phó",
    "phố",
    "kế",
    "đội",
    "hộ",
];

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("valid regex")
}

static SYLLABLE: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"^(ngh|ng|nh|ph|th|tr|ch|gh|gi|kh|qu|[bcdghklmnpqrstvx])?(u?[aeiouy]{1,3})(ng|nh|ch|[cmnpt])?$",
    )
});

const HONORIFIC: &str = r"(?:ong|ba|anh|chi|co|chu|bac|em|thay|cau|di|tien si|thac si|giao su|bac si|luat su|ky su|cu|gs|pgs|ts|ths|bs|bsckii|bscki|ls|ks|gs\.?ts|pgs\.?ts|dr|mr|mrs|ms)\.?";
static AFTER_HONORIFIC: LazyLock<Regex> = LazyLock::new(|| {
    regex(&format!(
        r"(?:^|[\s(,;:.\-+*])(?:ong \(ba\)|ong/ba|{HONORIFIC})\s*:?\s*$"
    ))
});

/// What announces a name: "Họ và tên:", "Đại diện:", "Người mua hàng".
static AFTER_LABEL: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?x)(?:^|[^a-z])(?:
        ho,?\ (?:va\ )?(?:chu\ dem,?\ )?(?:va\ )?ten(?:\ khai\ sinh)?(?:\ day\ du)?
            (?:\ (?:cua\ )?(?:nguoi\ [a-z\ ]{2,22}|vo|chong|cha|me|bo|ba|chu\ ho|khach\ hang|hoc\ sinh|be|con))?
      | ho\ ten[a-z\ ]{0,20}
      | ten\ (?:khach\ hang|nguoi\ [a-z\ ]{2,20}|chu\ ho|vo|chong|tai\ khoan|toi|cha|me|bo|hoc\ sinh)
      | (?:nguoi\ )?dai\ dien(?:\ (?:theo\ phap\ luat|phap\ luat|ben\ [ab]|boi|la|cu|moi))?
      | do(?:\ ong|\ ba)? | toi\ (?:la|ten\ la|ten) | khach\ hang | benh\ nhan
      | chu\ (?:ho|tai\ khoan|the|xe|nha|toa|hop\ dong|so\ huu)
      | nguoi\ (?:lap(?:\ phieu|\ bieu)?|nhan(?:\ hang|\ tien)?|gui(?:\ tien)?|mua(?:\ hang)?|ban(?:\ hang)?
            |ky|dong\ vay|vay|thu\ huong|thu\ tien|duoc\ bao\ hiem|benh|huong\ dan(?:\ khoa\ hoc)?|giao|lien\ he
            |bao\ lanh|lam\ (?:chung|don)(?:\ thu\ [a-z]+)?|(?:duoc\ )?uy\ quyen|(?:di\ )?khai(?:\ tu|\ sinh|\ bao)?|nha|yeu\ cau|nop(?:\ tien)?|(?:cho\ )?thue)
      | thanh\ vien | nhan\ vien | tu\ van\ vien | cong\ chung\ vien | giao\ dich\ vien | ky\ thuat\ vien
      | dai\ ly\ [a-z\ ]{0,10} | lai\ xe | tai\ xe | thu\ ky | ke\ toan(?:\ truong)? | thu\ quy
      | ben\ (?:duoc\ )?(?:mua|ban|vay|thue|uy\ quyen|cho|nhan|chuyen|tang)[a-z\ ]{0,14}
      | nguoi\ ky\ trich\ luc | giao\ vien[a-z\ ]* | can\ bo[a-z\ ]* | bac\ si[a-z\ ]* | phu\ huynh(?:\ em)?
      | (?:pho\ |tong\ )*(?:giam\ doc|chu\ tich) | truong\ (?:phong|ban|khoa) | tra(?:\ tien)?(?:\ cho)? | goi(?:\ dien)?(?:\ cho)?
      | (?:chau|em|con)\ (?:la|ten\ la)
      | vo\ chong | con\ (?:trai|gai|la) | gap(?:\ lai)? | chuyen\ khoan | hieu\ truong | voi | em\ gai | em\ trai
      | (?:vo|chong|bo|me|cha)\ la | cua\ (?:toi|chau)\ la | kinh\ (?:gui|moi)(?:\ (?:ong|ba|bac|anh|chi|co|chu))?
      )\s*(?:\([^)\n]{1,30}\)\s*)?[:,\-]?\s*(?:ong|ba|anh|chi|co|em)?\s*:?\s*$",
    )
});
/// An office before the name of who holds it: "Phó Thủ tướng Chính phủ Lê Văn Thành", "PCN Lê
/// Mạnh Hà". Up to eight words say of what.
static AFTER_OFFICE: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?:^|[^a-z])(?:(?:thu tuong|bo truong|thu truong|chu tich|chu nhiem|tong bi thu|bi thu|thong doc|cuc truong|vu truong|vien truong|chanh an|giam doc|hieu truong|truong ban|dai bieu|(?:dai|thuong|trung|thieu) tuong)(?: [a-z]+){0,8}|b?tcn|pcn|p?ttgtt|p?ttg|dong chi|d/c)\s+$",
    )
});
/// What makes the next words a place, a street or a school rather than a person.
static AFTER_PLACE: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?:^|[^a-z])(?:duong|pho|ngo|hem|so nha|dai lo|quan|huyen|phuong|xa|tinh|thanh pho|tp\.?|thi tran|thi xa|ap|thon|to|khu pho|khu|kcn|chung cu|toa(?: nha)?|cau|cho|dai hoc|truong|benh vien|cong chung|cong ty|cua hang|o|den|tai|du lich|nui|song|bien|\d+[a-z]?(?:/\d+)*|di|xi mang|ghe|tieu hoc|thcs|thpt|que quan|noi sinh|giong|hieu|quoc lo)\s*[:,]?\s*$",
    )
});
static NOT_A_NAME: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?:^| )(?:chu tri|tieu chuan|ban chi|ban chap|bo chinh|ra soat|ca nhan|to chuc|phu tho|van ban|hop nhat|su co|hat nhan|thiet hai|boi thuong|thu tuong|chinh phu|bo truong|chu nhiem|thong doc|cuc truong|vu truong|vien truong|ke hoach|dieu khoan|thi hanh|tong lien|thong tin|dien tu|noi nhan|nghi quyet|nghi dinh|thong tu|chi thi|quoc hoi|viet nam|ha noi|da nang|hai phong|can tho|ho chi minh|hoa ky|binh duong|kinh te|chu tich|giam doc|trieu dong|lam dong|quan ly|thuong mai|van phong|truong phong|ke toan|thu ky|hop dong|bien ban|quyet dinh|can cuoc|cho vay|cho thue|ho khau|tu van vien|thu truong|ho ten|dan toc|quoc tich|thuong tru|tam tru|dieu tri|thanh toan|cong hoa|doc lap|tu do|hanh phuc|bao hiem|dai dien|vo chong|chuc vu|chuc danh|van chuyen|phuong tien|thong bao|to khai|to trinh|bao cao|ho so|bang ke|phieu thu|phieu chi|phu luc|tong cong|thanh tien|dia chi|dien thoai|ma so|so tien|noi dung|ngay sinh|gioi tinh|nghe nghiep|ly do|kinh gui|kinh moi|kinh thu|tran trong|cong ty|khai sinh|ket hon|chung nhan|dang ky|xac nhan|uy quyen|chung minh|nhan dan|to quoc|phap luat|cong chung|bo phan|phong ban|noi o|noi cap|ghi chu|so du|khach hang|nguoi [a-z]+|ben (?:[ab]|vay|thue|mua|ban|giao|nhan|cho))(?: |$)",
    )
});
/// What follows a person's name on the same line.
static BEFORE_DETAILS: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"^\s*[,(]?\s*(?:\(?sinh |nam sinh|ns:? |cccd|cmnd|sdt|dt:? |so dien thoai|chuc vu|chuc danh|ma nv|ma nhan vien|tuoi|gioi tinh|so cccd|so cmnd|so dinh danh|- ?(?:tong |pho )?(?:giam doc|ke toan|truong|cong chuc|chuc vu|chu tich|thu ky)|, (?:chu tich|giam doc|giao vien|vien truong|to truong))",
    )
});
/// Boxes people sign under.
static SIGNATURE: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?:dai dien|nguoi|ben [ab]|vo|chong|giam doc|chu tich|thu ky|chu tri|chu toa|truong phong|truong khoa|cong chung vien|giao dich vien|hieu truong|khach hang|da ky|ky ten|chu ky|vien truong|em gai|em trai|than|tran trong|kinh thu|chau|con|phieu|thu quy|ke toan|gia dinh|bac si)",
    )
});
static ROW_NUMBER: LazyLock<Regex> = LazyLock::new(|| regex(r"^\s*(?:\d{1,3}[.)]?|[+*\-])\s+$"));
static BARE_NUMBER: LazyLock<Regex> = LazyLock::new(|| regex(r"^\s*\d{1,3}[.)]?\s+$"));

pub(super) fn is_syllable(word: &str) -> bool {
    word.len() <= 7 && SYLLABLE.is_match(word)
}

/// Whether a word is one of the family names.
pub fn is_family_name(word: &str) -> bool {
    FAMILY.contains(word)
}

pub(super) fn is_common_family_name(word: &str) -> bool {
    COMMON.contains(word)
}

struct Word {
    span: Range<usize>,
    /// Written in capitals throughout, a single letter being either.
    capitals: Option<bool>,
}

/// The capitalised syllables of the text, those outside `taken`.
fn capitalised(text: &Text, taken: &[Range<usize>]) -> Vec<Word> {
    let mut words = Vec::new();
    let mut at = 0;
    while at < text.len() {
        if !text.letter(at) {
            at += 1;
            continue;
        }
        let start = at;
        while at < text.len() && text.letter(at) {
            at += 1;
        }
        let capital = text.upper(start)
            && is_syllable(&text.plain[start..at])
            && !taken.iter().any(|t| t.contains(&start));
        if !capital {
            continue;
        }
        let capitals = (start + 1..at).filter(|i| text.upper(*i)).count();
        let capitals = match capitals {
            _ if at - start == 1 => None,
            0 => Some(false),
            n if n == at - start - 1 => Some(true),
            _ => continue,
        };
        words.push(Word {
            span: start..at,
            capitals,
        });
    }
    words
}

/// Runs of capitalised syllables parted by a space or two, written in one way.
fn runs(text: &Text, words: Vec<Word>) -> Vec<Vec<Range<usize>>> {
    let mut runs: Vec<Vec<Range<usize>>> = Vec::new();
    let mut style = None;
    for word in words {
        let joins = runs.last().and_then(|r| r.last()).is_some_and(|before| {
            let gap = &text.plain[before.end..word.span.start];
            matches!(gap, " " | "  ")
        });
        let same = match (style, word.capitals) {
            (Some(a), Some(b)) => a == b,
            _ => true,
        };
        if joins && same {
            style = style.or(word.capitals);
            runs.last_mut().expect("a run to join").push(word.span);
        } else {
            style = word.capitals;
            runs.push(vec![word.span]);
        }
    }
    runs
}

/// Two or more full names in one run, as signatures side by side are recognised; empty when the
/// words do not divide into names of three or four words that each start with a family name.
fn side_by_side(words: &[&str]) -> Vec<Range<usize>> {
    let mut best: Vec<Option<(f32, usize)>> = vec![None; words.len() + 1];
    best[0] = Some((0.0, 0));
    for end in 3..=words.len() {
        for (size, value) in [(3, 3.0), (4, 3.6), (5, 3.0)] {
            let Some(start) = end.checked_sub(size) else {
                continue;
            };
            let Some((before, _)) = best[start].filter(|_| is_family_name(words[start])) else {
                continue;
            };
            let bonus = if COMMON.contains(words[start]) {
                0.5
            } else {
                0.0
            };
            if best[end].is_none_or(|(score, _)| before + value + bonus > score) {
                best[end] = Some((before + value + bonus, size));
            }
        }
    }
    let mut names = Vec::new();
    let mut end = words.len();
    while let (true, Some((_, size))) = (end > 0, best[end]) {
        names.push(end - size..end);
        end -= size;
    }
    names.reverse();
    if names.len() > 1 && end == 0 {
        names
    } else {
        Vec::new()
    }
}

/// The lines above `at`, as far as a signature reaches.
fn above(text: &Text, at: usize) -> String {
    let start = text.line(at).0;
    let lines: Vec<&str> = text.plain[..start]
        .rsplit('\n')
        .filter(|l| !l.trim().is_empty())
        .take(SIGNATURE_LINES - 1)
        .collect();
    lines.join(" ")
}

struct Around<'t> {
    /// The line up to the name and after it.
    before: &'t str,
    after: &'t str,
}

fn around<'t>(text: &'t Text, span: &Range<usize>) -> Around<'t> {
    let (start, end) = text.line(span.start);
    Around {
        before: &text.plain[start..span.start],
        after: &text.plain[span.end..end.max(span.end)],
    }
}

/// Whether the line of a name is that name and one other: "Lê Văn An và Trần Mỹ Lệ".
fn in_a_couple(text: &Text, span: &Range<usize>) -> bool {
    static NAME: LazyLock<Regex> = LazyLock::new(|| regex(r"^\W*([a-z]+)(?: [a-z]+){2,3}\W*$"));
    const AND: &str = " va ";
    let Around { before, after } = around(text, span);
    let (start, end) = text.line(span.start);
    let (other, rest) = if before.ends_with(AND) {
        (start..span.start - AND.len(), after)
    } else if after.starts_with(AND) {
        (span.end + AND.len()..end, before)
    } else {
        return false;
    };
    let capitals = other
        .clone()
        .filter(|i| text.letter(*i) && (*i == other.start || !text.letter(i - 1)))
        .all(|i| text.upper(i));
    let name = NAME.captures(&text.plain[other]);
    capitals
        && name.is_some_and(|c| is_family_name(&c[1]))
        && !rest.bytes().any(|b| b.is_ascii_alphanumeric())
}

fn score(text: &Text, words: &[Range<usize>]) -> f32 {
    let span = words[0].start..words[words.len() - 1].end;
    let plain = &text.plain[span.clone()];
    let family = &text.plain[words[0].clone()];
    let Around { before, after } = around(text, &span);

    let mut score = match words.len() {
        2 => 0.5,
        3 | 4 => 1.5,
        5 => 0.0,
        _ => -3.0,
    };
    if is_family_name(family) {
        score += 2.0;
    }
    if COMMON.contains(family) {
        score += 0.5;
    }
    if AFTER_HONORIFIC.is_match(before) {
        score += 3.0;
    }
    if AFTER_LABEL.is_match(before) {
        score += 3.0;
    }
    if BEFORE_DETAILS.is_match(after) {
        score += 2.0;
    }
    if (3..=4).contains(&words.len()) && is_family_name(family) && AFTER_OFFICE.is_match(before) {
        score += 2.0;
    }
    let nothing = |s: &str| !s.bytes().any(|b| b.is_ascii_alphanumeric());
    let alone = nothing(before) || before.ends_with("   ");
    if alone && (nothing(after) || after.starts_with("   ")) {
        if SIGNATURE.is_match(&above(text, span.start)) {
            score += 2.0;
        }
    } else if BARE_NUMBER.is_match(before) {
        score += 1.0;
    }
    if in_a_couple(text, &span) {
        score += 1.5;
    }
    if AFTER_PLACE.is_match(before) && !ROW_NUMBER.is_match(before) {
        score -= 4.0;
    }
    let first = text.words(words[0].start, words[0].end).to_lowercase();
    if NOT_A_NAME.is_match(plain) || OF_AN_OFFICE.contains(&first.as_str()) {
        score -= 4.0;
    }
    if after.trim_start().starts_with(':') {
        score -= 3.0;
    }
    score
}

/// Drops "Ông", "Bà" and the like from the start of a run in capitals or at a line's start.
fn without_address<'w>(text: &Text, mut words: &'w [Range<usize>]) -> &'w [Range<usize>] {
    let address =
        |w: &Range<usize>| ADDRESS.contains(&text.words(w.start, w.end).to_lowercase().as_str());
    while words.len() >= 3 && address(&words[0]) {
        words = &words[1..];
    }
    words
}

/// The words up to where the next label begins: recognition closes the gap between the columns
/// of a form, as in "Lê Văn An Sinh năm: 1960".
fn before_label<'w>(text: &Text, words: &'w [Range<usize>]) -> Vec<&'w [Range<usize>]> {
    static NEXT: LazyLock<Regex> = LazyLock::new(|| {
        regex(
            r"^(?:sinh (?:nam|ngay)|chuc (?:vu|danh)|quoc tich|ma (?:nv|nhan vien|so|kh)|nam (?:sinh|/)|nu(?: |$|/)|ho(?:,| va ten| ten| chu dem)|gioi tinh|dan toc|tuoi\W|dia chi|dien thoai|ngay |noi |que quan|nghe nghiep|so (?:cccd|cmnd|dien|nha|tai)|phong ban|chu tich|pho chu tich|(?:pho |tong )?giam doc|ke toan|truong phong|cong chung vien|can cuoc|thuong tru|tru tai|ky ten|nguoi |dai dien|ben [ab]|bs[. ]|ths[. ]|bac si|quan he|sdt|cccd|cmnd)",
        )
    });
    let mut parts = Vec::new();
    let mut start = 0;
    for (i, word) in words.iter().enumerate() {
        if i > start && NEXT.is_match(&text.plain[word.start..]) {
            parts.push(&words[start..i]);
            start = i;
        }
    }
    parts.push(&words[start..]);
    parts
}

/// Every name of a person, in the order of the text. `taken` are the places of organisations.
pub fn find(text: &Text, taken: &[Range<usize>]) -> Vec<Person> {
    let mut found = Vec::new();
    let runs = runs(text, capitalised(text, taken));
    for run in runs.iter().flat_map(|run| before_label(text, run)) {
        let run = without_address(text, run);
        if run.len() < 2 {
            continue;
        }
        let words: Vec<&str> = run.iter().map(|r| &text.plain[r.clone()]).collect();
        let several = if words.len() >= 6 {
            side_by_side(&words)
        } else {
            Vec::new()
        };
        let start = run[0].start;
        let announced = |at: usize| {
            let before = around(text, &(at..at)).before;
            SIGNATURE.is_match(&above(text, at))
                || AFTER_HONORIFIC.is_match(before)
                || AFTER_LABEL.is_match(before)
        };
        if !several.is_empty() && !NOT_A_NAME.is_match(&words.join(" ")) && announced(start) {
            found.extend(several.into_iter().map(|w| Person {
                span: run[w.start].start..run[w.end - 1].end,
                score: 5.0,
            }));
            continue;
        }
        let score = score(text, run);
        if score >= ENOUGH {
            found.push(Person {
                span: start..run[run.len() - 1].end,
                score,
            });
        }
    }
    found
}

/// Whether a name is that of a street, a ward or a school: "đường Trần Hưng Đạo".
pub fn is_place(text: &Text, span: &Range<usize>) -> bool {
    let before = around(text, span).before;
    AFTER_PLACE.is_match(before)
        && !ROW_NUMBER.is_match(before)
        && !AFTER_HONORIFIC.is_match(before)
}

/// "nữ" or "nam", from how the person is addressed or named; `None` when nothing says so.
pub fn is_female(text: &Text, span: &Range<usize>) -> Option<bool> {
    static MRS: LazyLock<Regex> = LazyLock::new(|| {
        regex(r"(?:^|[^a-z/(])(?:ba|chi|co|vo|em gai|con gai|me)\s*(?:la)?\s*:?\s*$")
    });
    static MR: LazyLock<Regex> = LazyLock::new(|| {
        regex(r"(?:^|[^a-z/(])(?:ong|anh|chu|chong|em trai|con trai|cha|bo)\s*(?:la)?\s*:?\s*$")
    });
    let before = around(text, span).before;
    if MRS.is_match(before) {
        return Some(true);
    }
    if MR.is_match(before) {
        return Some(false);
    }
    named_female(&text.plain[span.clone()])
}

/// What the middle name says: "Thị" women have, "Văn" men.
pub fn named_female(norm: &str) -> Option<bool> {
    let mut middle = norm.split_whitespace().skip(1).peekable();
    while let Some(word) = middle.next() {
        match word {
            _ if middle.peek().is_none() => return None,
            "thi" => return Some(true),
            "van" => return Some(false),
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(text: &str) -> Vec<String> {
        let text = Text::new(text);
        let found = find(&text, &[]);
        found
            .iter()
            .map(|p| text.words(p.span.start, p.span.end))
            .collect()
    }

    #[test]
    fn names_are_found_by_label_address_and_signature() {
        assert_eq!(names("Họ và tên: LÊ THỊ HOA"), ["LÊ THỊ HOA"]);
        assert_eq!(
            names("Tôi có gặp ông Tạ Quang và chị Vi Lan hôm qua"),
            ["Tạ Quang", "Vi Lan"]
        );
        assert_eq!(names("Ho va ten: Do Van Bay"), ["Do Van Bay"]);
        assert_eq!(names("GIÁM ĐỐC\n\nTrần Quốc Toản"), ["Trần Quốc Toản"]);
        assert_eq!(
            names("Bên A          Bên B\nĐặng Hữu Tài Bùi Lan Thủy"),
            ["Đặng Hữu Tài", "Bùi Lan Thủy"]
        );
    }

    #[test]
    fn places_headings_and_labels_are_no_names() {
        for text in [
            "Địa chỉ: 12 đường Trần Hưng Đạo, quận Hoàn Kiếm",
            "CỘNG HÒA XÃ HỘI CHỦ NGHĨA VIỆT NAM",
            "Trường Lê Quý Đôn",
            "Quê quán: Hồ Chí Minh",
            "Tổng cộng thành tiền",
        ] {
            assert_eq!(names(text), Vec::<String>::new(), "{text}");
        }
    }

    #[test]
    fn address_and_middle_name_tell_men_from_women() {
        let female = |raw: &str, name: &str| {
            let text = Text::new(raw);
            let at = text.plain.find(name).unwrap();
            is_female(&text, &(at..at + name.len()))
        };
        assert_eq!(female("Bà: Lê Thanh An", "le thanh an"), Some(true));
        assert_eq!(female("ông Lê Thanh An", "le thanh an"), Some(false));
        assert_eq!(female("Ông (bà) Lê Thanh An", "le thanh an"), None);
        assert_eq!(female("Khách hàng: Lê Thị An", "le thi an"), Some(true));
        assert_eq!(named_female("le thi"), None);
    }
}
