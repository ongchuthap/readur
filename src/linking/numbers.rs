//! Numbers, dates and addresses printed next to a name, and the numbers that name the paper.

use std::ops::Range;
use std::sync::LazyLock;

use chrono::{Datelike, NaiveDate};
use regex::Regex;

use super::text::Text;
use crate::parties::identifiers::{is_tax_code, phone};

/// Units looked at after a name for what is said about it.
const REACH: usize = 420;
const LINES: usize = 7;
const MAX_NUMBERS: usize = 60;

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("valid regex")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumberKind {
    /// An ID card number or passport.
    Personal,
    Tax,
    Phone,
    Email,
    /// The number of a contract, an invoice, a customer.
    Paper,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Number {
    pub kind: NumberKind,
    pub span: Range<usize>,
    /// The form it is compared in.
    pub value: String,
}

static PERSONAL: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?:cccd|cmnd|cmt|can cuoc(?: cong dan)?|chung minh(?: nhan dan| thu)?|dinh danh ca nhan(?: cua chu ho)?|giay to phap ly cua ca nhan|ho chieu)[^\n\d]{0,24}?([a-z]?\d(?:[ .]?\d){6,11})(?:$|[^\d])",
    )
});
static BARE_PERSONAL: LazyLock<Regex> =
    LazyLock::new(|| regex(r"(?:^|[^\d.\-/])(0\d{2}[0-3]\d{8})(?:$|[^\d.])"));
static TAX: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?:mst|ma so thue|ma so doanh nghiep|mst/mdn)[^\n\d]{0,12}?(\d(?:[ .]?\d){9}(?:-\d{3})?)(?:$|[^\d])",
    )
});
static PHONE: LazyLock<Regex> = LazyLock::new(|| {
    regex(r"(?:^|[^\d./\-])((?:\+84|0084|0)[ .]?(?:\d[ .\-]?){8,9}\d?)(?:$|[^\d/])")
});
static PHONE_LABEL: LazyLock<Regex> = LazyLock::new(|| {
    regex(r"(?:dien thoai|sdt|dt|so dt|di dong|tel|phone|mobile|hotline|lien he|goi)[^\n]{0,30}$")
});
static EMAIL: LazyLock<Regex> =
    LazyLock::new(|| regex(r"[a-z0-9][a-z0-9._%+\-]*@[a-z0-9\-]+(?:\.[a-z0-9\-]+)+"));
static PAPER: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?x)(?:^|[^a-z])(?:
        so\ (?:hop\ dong|hoa\ don|hd|van\ ban|quyet\ dinh|chung\ tu|bien\ ban|phieu|don\ hang|ho\ so)
      | hop\ dong\ (?:tin\ dung\ |lao\ dong\ |thue\ nha\ )?so
      | hoa\ don\ so | ma\ (?:khach\ hang|kh|hop\ dong|don\ hang|ho\ so)
      | so
      )\s*:?\s*([a-z0-9][a-z0-9./\-]{3,40})",
    )
});
static DAY: LazyLock<Regex> = LazyLock::new(|| {
    regex(r"(?:^|[^\d/.\-])(\d{1,2})\s?[/.\-]\s?(\d{1,2})\s?[/.\-]\s?((?:19|20)\d{2})(?:$|[^\d/])")
});
static DAY_IN_WORDS: LazyLock<Regex> = LazyLock::new(|| {
    regex(r"(?:ngay\s*:?\s*)?(\d{1,2})\s+thang\s+(\d{1,2})\s*,?\s+nam\s+((?:19|20)\d{2})")
});
static BORN: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?:ngay,? (?:thang,? nam )?sinh|sinh ngay|sinh|ns|ngay sinh|nam sinh|sinh nam)\s*:?\s*$",
    )
});
static BORN_YEAR: LazyLock<Regex> =
    LazyLock::new(|| regex(r"(?:sinh nam|nam sinh|ns|sinh)\s*:?\s*((?:19|20)\d{2})(?:$|[^\d/])"));
static WARD: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?:^|[^a-z])(?:phuong|xa|thi tran|p\.)\s+([a-z0-9][a-z0-9]*(?: [a-z][a-z]*){0,3})\s*(?:,|;|\.|\n|$|\(|-| huyen| quan| thi xa| thanh pho| tp)",
    )
});
/// What a date is that is not the day of the paper.
static OTHER_DAY: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?:sinh|ns|cap ngay|cap|ngay cap|den ngay|den|het han|thoi han|han thanh toan|truoc ngay|truoc|hieu luc|tu)\s*:?\s*(?:ngay\s*:?\s*)?$",
    )
});

fn day(d: &str, m: &str, y: &str) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(y.parse().ok()?, m.parse().ok()?, d.parse().ok()?)
}

/// Every full date of the text with its place.
pub(super) fn days(plain: &str) -> Vec<(Range<usize>, NaiveDate)> {
    let mut found = Vec::new();
    for pattern in [&DAY, &DAY_IN_WORDS] {
        for c in pattern.captures_iter(plain) {
            let (first, last) = (c.get(1).expect("day"), c.get(3).expect("year"));
            if let Some(date) = day(&c[1], &c[2], &c[3]) {
                found.push((first.start()..last.end(), date));
            }
        }
    }
    found.sort_by_key(|(span, _)| span.start);
    found
}

/// The numbers of a text that name a person, an organisation or a paper.
pub fn find(text: &Text) -> Vec<Number> {
    let plain = &text.plain;
    let digits = |s: &str| -> String { s.chars().filter(char::is_ascii_alphanumeric).collect() };
    let mut found: Vec<Number> = Vec::new();
    let mut add = |kind, span: Range<usize>, value: String| {
        let overlaps = found
            .iter()
            .any(|n| n.span.start < span.end && span.start < n.span.end);
        if !overlaps && found.len() < MAX_NUMBERS {
            found.push(Number { kind, span, value });
        }
    };
    for c in PERSONAL.captures_iter(plain) {
        let m = c.get(1).expect("number");
        let value = digits(m.as_str()).to_uppercase();
        if matches!(value.len(), 8 | 9 | 12) {
            add(NumberKind::Personal, m.range(), value);
        }
    }
    for c in TAX.captures_iter(plain) {
        let m = c.get(1).expect("number");
        let value = digits(m.as_str());
        if is_tax_code(&value) {
            add(NumberKind::Tax, m.range(), value);
        }
    }
    for c in BARE_PERSONAL.captures_iter(plain) {
        let m = c.get(1).expect("number");
        add(NumberKind::Personal, m.range(), m.as_str().to_string());
    }
    for m in EMAIL.find_iter(plain) {
        let value = m.as_str().trim_end_matches('.').to_string();
        add(NumberKind::Email, m.start()..m.start() + value.len(), value);
    }
    for c in PHONE.captures_iter(plain) {
        let m = c.get(1).expect("number");
        let printed = m.as_str().trim_end_matches([' ', '.', '-']);
        let value = phone(printed);
        let span = m.start()..m.start() + printed.len();
        let line = text.line(m.start()).0;
        let mobile = value.len() == 10 && matches!(&value[..2], "03" | "05" | "07" | "08" | "09");
        let landline = value.len() == 11 && value.starts_with("02");
        if mobile
            || landline
            || (value.len() == 10 && PHONE_LABEL.is_match(&plain[line..m.start()]))
        {
            add(NumberKind::Phone, span, value);
        }
    }
    for c in PAPER.captures_iter(plain) {
        let m = c.get(1).expect("number");
        let printed = m.as_str().trim_end_matches(['.', '-', '/']);
        let digits = printed.chars().filter(char::is_ascii_digit).count();
        let whole = c.get(0).expect("match").as_str();
        // "Số: 12" is on many papers; a number with its year or kind is this one's.
        let labelled = !whole
            .trim_start_matches(|c: char| !c.is_ascii_alphabetic())
            .starts_with("so:")
            && !whole
                .trim_start_matches(|c: char| !c.is_ascii_alphabetic())
                .starts_with("so ")
            || whole.contains("so h")
            || whole.contains("so v")
            || whole.contains("so q");
        let telling =
            printed.len() >= 6 && (printed.contains('/') || printed.contains('-') || digits >= 6);
        if digits >= 3 && (telling || labelled && printed.len() >= 5) && !looks_like_date(printed) {
            add(
                NumberKind::Paper,
                m.start()..m.start() + printed.len(),
                printed.to_string(),
            );
        }
    }
    found.sort_by_key(|n| n.span.start);
    found
}

fn looks_like_date(printed: &str) -> bool {
    let parts: Vec<&str> = printed.split(['/', '-', '.']).collect();
    parts.len() >= 2
        && parts
            .iter()
            .all(|p| p.len() <= 4 && p.bytes().all(|b| b.is_ascii_digit()))
        && parts.last().is_some_and(|y| y.len() == 4)
        && parts.len() == 3
}

/// The day of the paper: the first date near its top or foot that is not somebody's birthday, a
/// deadline or the day a card was issued.
pub fn paper_day(text: &Text) -> Option<NaiveDate> {
    let plain = &text.plain;
    let this_year = chrono::Utc::now().year();
    days(plain)
        .into_iter()
        .filter(|(span, date)| {
            (1900..=this_year + 1).contains(&date.year())
                && !OTHER_DAY.is_match(&plain[text.line(span.start).0..span.start])
        })
        .map(|(_, date)| date)
        .next()
}

/// What is printed with one name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Details {
    pub birth: Option<NaiveDate>,
    pub birth_year: Option<i32>,
    pub personal: Option<String>,
    pub tax: Option<String>,
    pub phones: Vec<String>,
    pub emails: Vec<String>,
    /// The commune or ward of the address, plain.
    pub ward: Option<String>,
}

/// The stretch after a name that speaks of it: to the next name, a few lines at most.
fn stretch(text: &Text, name: &Range<usize>, names: &[Range<usize>]) -> Range<usize> {
    let next = names
        .iter()
        .map(|n| n.start)
        .filter(|s| *s >= name.end)
        .min()
        .unwrap_or(text.len());
    let mut end = next.min(name.end + REACH).min(text.len());
    let mut lines = 0;
    for (i, b) in text.plain.as_bytes()[name.end..end].iter().enumerate() {
        if *b == b'\n' {
            lines += 1;
            if lines == LINES {
                end = name.end + i;
                break;
            }
        }
    }
    name.end..end
}

/// The names printed side by side on one line, and which of them this one is.
fn beside<'n>(
    text: &Text,
    name: &Range<usize>,
    names: &'n [Range<usize>],
) -> (usize, Vec<&'n Range<usize>>) {
    let (start, end) = text.line(name.start);
    let beside: Vec<&Range<usize>> = names
        .iter()
        .filter(|n| n.start >= start && n.end <= end)
        .collect();
    let place = beside.iter().position(|n| n.start == name.start);
    (place.unwrap_or(0), beside)
}

/// A birthday when the paper prints one, and the year.
type Birth = (Option<NaiveDate>, i32);

/// Every birthday or year of birth in a stretch, with its place.
fn births(text: &Text, area: &Range<usize>) -> Vec<(Range<usize>, Birth)> {
    let plain = &text.plain;
    let mut found: Vec<_> = days(&plain[area.clone()])
        .into_iter()
        .map(|(span, date)| (area.start + span.start..area.start + span.end, date))
        .filter(|(span, _)| born_here(text, span.start))
        .map(|(span, date)| (span, (Some(date), date.year())))
        .collect();
    for c in BORN_YEAR.captures_iter(&plain[area.clone()]) {
        let m = c.get(1).expect("year");
        let year = m.as_str().parse().unwrap_or(0);
        found.push((area.start + m.start()..area.start + m.end(), (None, year)));
    }
    found.sort_by_key(|(span, _)| span.start);
    found
}

/// What the text says of the name at `name`, `names` being all names of its kind.
pub fn details(
    text: &Text,
    name: &Range<usize>,
    names: &[Range<usize>],
    numbers: &[Number],
) -> Details {
    let (place, row) = beside(text, name, names);
    let own = stretch(text, name, names);
    let last = row.last().map_or(name.end, |n| n.end);
    // Under names side by side, what follows is given out by order.
    let below = stretch(text, &(last..last), names);
    let line_end = text.line(name.start).1;

    let all = births(text, &(own.start..own.end.max(below.end)));
    let birth = share(&all, place, row.len(), &own, &below, line_end);
    let of_kind = |kind: NumberKind| -> Vec<String> {
        let all: Vec<(Range<usize>, String)> = numbers
            .iter()
            .filter(|n| n.kind == kind)
            .map(|n| (n.span.clone(), n.value.clone()))
            .collect();
        share(&all, place, row.len(), &own, &below, line_end)
    };
    let ward = WARD
        .captures(&text.plain[own.clone()])
        .map(|c| c[1].trim().to_string());
    Details {
        birth: birth.first().and_then(|b| b.0),
        birth_year: birth.first().map(|b| b.1).filter(|y| *y > 1850),
        personal: of_kind(NumberKind::Personal).into_iter().next(),
        tax: of_kind(NumberKind::Tax).into_iter().next(),
        phones: of_kind(NumberKind::Phone),
        emails: of_kind(NumberKind::Email),
        ward,
    }
}

/// Which of `all` belong to a name: with nothing beside it all in its own stretch; else what
/// stands on its line before the next name, or its place below when there is one for each.
fn share<T: Clone>(
    all: &[(Range<usize>, T)],
    place: usize,
    count: usize,
    own: &Range<usize>,
    below: &Range<usize>,
    line_end: usize,
) -> Vec<T> {
    let within = |area: Range<usize>| -> Vec<T> {
        let inside = all
            .iter()
            .filter(|(s, _)| area.start <= s.start && s.end <= area.end);
        inside.map(|(_, value)| value.clone()).collect()
    };
    if count <= 1 {
        return within(own.clone());
    }
    let beside = within(own.start..own.end.min(line_end));
    if !beside.is_empty() {
        return beside;
    }
    let under = within(below.start.max(line_end)..below.end.max(line_end));
    if under.len() < count {
        return Vec::new();
    }
    under.get(place).cloned().into_iter().collect()
}

/// Whether the date at `at` is announced as a birthday, on its line or as a column of a table.
fn born_here(text: &Text, at: usize) -> bool {
    let start = text.line(at).0;
    if BORN.is_match(&text.plain[start..at]) {
        return true;
    }
    let bare = !text.plain[start..at].contains("ngay") && !text.plain[start..at].contains("cap");
    bare && text.plain[..start].contains("ngay sinh  quan he")
        || bare
            && text.plain[..start].lines().rev().take(8).any(|l| {
                l.contains("ho va ten") && l.contains("ngay sinh") && l.contains("quan he")
            })
}

/// The ward or commune of an address, plain, for comparing.
pub fn ward_of(address: &str) -> Option<String> {
    let text = Text::new(address);
    WARD.captures(&text.plain).map(|c| c[1].trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(raw: &str) -> Vec<(NumberKind, String)> {
        let text = Text::new(raw);
        find(&text).into_iter().map(|n| (n.kind, n.value)).collect()
    }

    #[test]
    fn numbers_are_told_apart_by_label_and_form() {
        use NumberKind::*;
        assert_eq!(
            found("CCCD số: 001 085 000 123 cấp ngày 02/05/2021, ĐT 0912 345 678"),
            [
                (Personal, "001085000123".into()),
                (Phone, "0912345678".into())
            ]
        );
        assert_eq!(
            found("Mã số thuế: 0100109106"),
            [(Tax, "0100109106".into())]
        );
        assert!(found("Mã số thuế: 0100109107").iter().all(|n| n.0 != Tax));
        assert_eq!(
            found("Số: 12/2020/HĐTN gửi An.Le@Example.vn."),
            [
                (Paper, "12/2020/hdtn".into()),
                (Email, "an.le@example.vn".into())
            ]
        );
        assert_eq!(
            found("Mã khách hàng: PD0123456789"),
            [(Paper, "pd0123456789".into())]
        );
        assert!(found("Số: 12, số nhà 45, ngày 01/02/2003").is_empty());
    }

    #[test]
    fn details_belong_to_the_name_they_follow() {
        let text = Text::new(
            "Ông Lê Văn A, sinh năm 1960, ĐT 0912345678\nThường trú: xã Phú Cát, huyện X\n\
             Bà Trần Thị B\nSinh ngày: 03/04/1965",
        );
        let at = |name: &str| {
            let i = text.plain.find(name).unwrap();
            i..i + name.len()
        };
        let names = [at("le van a"), at("tran thi b")];
        let numbers = find(&text);
        let a = details(&text, &names[0], &names, &numbers);
        assert_eq!((a.birth_year, a.birth), (Some(1960), None));
        assert_eq!(a.phones, ["0912345678"]);
        assert_eq!(a.ward.as_deref(), Some("phu cat"));
        let b = details(&text, &names[1], &names, &numbers);
        assert_eq!(b.birth, NaiveDate::from_ymd_opt(1965, 4, 3));
        assert!(b.phones.is_empty());
    }

    #[test]
    fn names_side_by_side_share_out_what_follows_by_order() {
        let text = Text::new(
            "Tên vợ: Trần Thị B    Tên chồng: Lê Văn A\nNgày sinh: 03/04/1965    Ngày sinh: 01/02/1960",
        );
        let at = |name: &str| {
            let i = text.plain.find(name).unwrap();
            i..i + name.len()
        };
        let names = [at("tran thi b"), at("le van a")];
        let years: Vec<_> = names
            .iter()
            .map(|n| details(&text, n, &names, &[]).birth_year)
            .collect();
        assert_eq!(years, [Some(1965), Some(1960)]);
    }

    #[test]
    fn the_day_of_a_paper_is_not_a_birthday() {
        let day = |raw: &str| paper_day(&Text::new(raw)).map(|d| d.to_string());
        assert_eq!(
            day("Sinh ngày 01/02/1960\nHà Nội, ngày 5 tháng 6 năm 2019").as_deref(),
            Some("2019-06-05")
        );
        assert_eq!(day("CCCD cấp ngày 01/02/2020"), None);
    }
}
