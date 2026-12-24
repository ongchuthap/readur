//! Reads one text: who and what it names, what it says about them, and the paper's own number
//! and day.

use std::ops::Range;
use std::sync::LazyLock;

use chrono::NaiveDate;
use regex::Regex;
use uuid::Uuid;

use super::directory::{Directory, KnownName};
use super::due::due_day;
use super::letterhead::{self, Letterhead, Named};
use super::numbers::{self, Details, Number};
use super::relations::{self, Stated};
use super::text::{norm, title_case, Text};
use super::{orgs, persons};
use crate::parties::catalogue::PartyKind;

/// Longest text read: what comes after is an appendix.
pub const MAX_CHARS: usize = 400_000;
/// Most names taken from one text; a list of more is a directory, not a paper about them.
const MAX_NAMES: usize = 200;

/// One place where a name stands.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub kind: PartyKind,
    pub span: Range<usize>,
    pub norm: String,
    pub score: f32,
    /// Whether the rules found it, a known name, or both.
    pub ruled: bool,
    pub known: bool,
}

/// One name with everything the text says about who it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Name {
    pub kind: PartyKind,
    /// As it is best written.
    pub name: String,
    pub norm: String,
    /// The place that says most.
    pub span: Range<usize>,
    pub score: f32,
    pub ruled: bool,
    pub known: bool,
    pub role: Option<&'static str>,
    pub female: Option<bool>,
    pub details: Details,
    /// The paper names more than one person so: with two birthdays or two ID numbers.
    pub several: bool,
}

pub struct Reading {
    pub names: Vec<Name>,
    pub places: Vec<Place>,
    pub numbers: Vec<Number>,
    pub stated: Vec<Stated>,
    /// What the paper says of itself.
    pub head: Letterhead,
    pub day: Option<NaiveDate>,
    /// By when it wants something done, or when it runs out.
    pub due: Option<NaiveDate>,
}

impl Reading {
    /// The number that tells this paper from others.
    pub fn paper_number(&self) -> Option<&str> {
        self.head.number.as_ref().map(|n| n.name.as_str())
    }
}

/// Every place of a name, places inside longer ones left out.
pub fn places(text: &Text, known: &Directory) -> Vec<Place> {
    let place = |kind, span: Range<usize>, score, ruled| Place {
        kind,
        norm: norm(text.slice(span.start, span.end)),
        span,
        score,
        ruled,
        known: !ruled,
    };
    let listed = known.find(text);
    let org_spans = orgs::find(text);
    let mut found: Vec<Place> = org_spans
        .iter()
        .map(|s| place(PartyKind::Organization, s.clone(), 5.0, true))
        .collect();
    let people = persons::find(text, &org_spans);
    found.extend(
        people
            .into_iter()
            .map(|p| place(PartyKind::Person, p.span, p.score, true)),
    );
    // A name found by its label is known in the rest of the paper too.
    let here = Directory::new(
        found
            .iter()
            .map(|p| KnownName {
                party: Uuid::nil(),
                kind: p.kind,
                name: text.words(p.span.start, p.span.end),
            })
            .collect(),
    );
    let again: Vec<_> = here
        .find(text)
        .into_iter()
        .filter(|(_, span)| !found.iter().any(|p| p.span == *span))
        .collect();
    for (kind, span) in again {
        if kind == PartyKind::Organization || !persons::is_place(text, &span) {
            found.push(place(kind, span, 4.5, true));
        }
    }
    for (kind, span) in listed {
        if kind == PartyKind::Person && persons::is_place(text, &span) {
            continue;
        }
        if let Some(same) = found.iter_mut().find(|p| p.span == span && p.kind == kind) {
            same.known = true;
        } else {
            found.push(place(kind, span, 5.0, false));
        }
    }
    // Longer first; what overlaps a longer one is part of it.
    found.sort_by_key(|p| (std::cmp::Reverse(p.span.len()), p.span.start));
    let mut kept: Vec<Place> = Vec::with_capacity(found.len());
    for place in found {
        let overlaps = |k: &Place| k.span.start < place.span.end && place.span.start < k.span.end;
        if !kept.iter().any(overlaps) {
            kept.push(place);
        }
    }
    kept.sort_by_key(|p| p.span.start);
    kept
}

/// How a name is written best: with its accents, not in capitals.
fn display(kind: PartyKind, printed: &str) -> String {
    match kind {
        PartyKind::Organization => orgs::display(printed),
        PartyKind::Person if !printed.chars().any(char::is_lowercase) => title_case(printed),
        PartyKind::Person => printed.to_string(),
    }
}

/// Only what the paper says of itself, its day and its deadline.
pub fn read_head(raw: &str) -> (Letterhead, Option<NaiveDate>, Option<NaiveDate>) {
    let text = Text::new(cut(raw));
    let head = letterhead::read(&text);
    let day = paper_day(&text, &head);
    let due = due_day(&text, day);
    (head, day, due)
}

fn cut(raw: &str) -> &str {
    let end = raw.char_indices().nth(MAX_CHARS).map_or(raw.len(), |c| c.0);
    &raw[..end]
}

pub fn read(raw: &str, known: &Directory) -> Reading {
    let text = Text::new(cut(raw));
    let places = places(&text, known);
    let numbers = numbers::find(&text);
    let mut names: Vec<Name> = Vec::new();
    for kind in [PartyKind::Person, PartyKind::Organization] {
        let of_kind: Vec<&Place> = places.iter().filter(|p| p.kind == kind).collect();
        let spans: Vec<Range<usize>> = of_kind.iter().map(|p| p.span.clone()).collect();
        // What is said of a company ends where its spokesman's particulars begin, and the reverse.
        let all: Vec<Range<usize>> = places.iter().map(|p| p.span.clone()).collect();
        let bounds = if kind == PartyKind::Organization {
            &all
        } else {
            &spans
        };
        for place in of_kind {
            let details = numbers::details(&text, &place.span, bounds, &numbers);
            let role = role(&text, &places, place);
            let printed = text.words(place.span.start, place.span.end);
            let female = (kind == PartyKind::Person)
                .then(|| persons::is_female(&text, &place.span))
                .flatten();
            let earlier = names
                .iter()
                .position(|n| n.kind == kind && n.norm == place.norm);
            match earlier {
                Some(i) => names[i].add(place, printed, role, female, details),
                None if names.len() < MAX_NAMES => names.push(Name {
                    kind,
                    name: display(kind, &printed),
                    norm: place.norm.clone(),
                    span: place.span.clone(),
                    score: place.score,
                    ruled: place.ruled,
                    known: place.known,
                    role,
                    female,
                    details,
                    several: false,
                }),
                None => {}
            }
        }
    }
    tax_code_of_the_registered(&text, &mut names);
    let stated = relations::find(&text, &places);
    let head = letterhead::read(&text);
    let named = [
        (PartyKind::Organization, &head.issuer, "issuer"),
        (PartyKind::Person, &head.signer, "signer"),
    ];
    for (kind, found, role) in named {
        if let Some(found) = found {
            name_with_role(&mut names, kind, found, role);
        }
    }
    let day = paper_day(&text, &head);
    let due = due_day(&text, day);
    Reading {
        names,
        places,
        numbers,
        stated,
        head,
        day,
        due,
    }
}

/// The day of the paper. One in the head that nobody can read is left open: the next date in
/// the text would be that of something else.
pub fn paper_day(text: &Text, head: &Letterhead) -> Option<NaiveDate> {
    let elsewhere = || numbers::paper_day(text).filter(|_| !head.day_unreadable && !head.official);
    head.day.or_else(elsewhere)
}

/// Gives a name from the head or foot of the paper its role, and adds it when it was not found
/// in the text.
fn name_with_role(names: &mut Vec<Name>, kind: PartyKind, found: &Named, role: &'static str) {
    let norm = norm(&found.name);
    let same = |n: &&mut Name| n.kind == kind && n.norm == norm;
    if let Some(name) = names.iter_mut().find(same) {
        name.role = stronger(name.role, Some(role));
        name.ruled = true;
        return;
    }
    names.push(Name {
        kind,
        name: found.name.clone(),
        norm,
        span: found.span.clone(),
        score: 5.0,
        ruled: true,
        known: false,
        role: Some(role),
        female: None,
        details: Details::default(),
        several: false,
    });
}

/// On a certificate of registration the code stands between the office that issues it and the
/// company it is given to: it is the company's.
fn tax_code_of_the_registered(text: &Text, names: &mut [Name]) {
    static OFFICE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:so|phong dang ky|uy ban nhan dan|ubnd|(?:chi )?cuc thue) ")
            .expect("valid regex")
    });
    static REGISTERED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"ten (?:cong ty|doanh nghiep|nguoi nop thue|ho kinh doanh)[a-z ]*:\s*$")
            .expect("valid regex")
    });
    let registered = names.iter().position(|n| {
        let line = text.line(n.span.start).0;
        n.kind == PartyKind::Organization
            && n.details.tax.is_none()
            && REGISTERED.is_match(&text.plain[line..n.span.start])
    });
    let office = names.iter().position(|n| {
        n.kind == PartyKind::Organization && n.details.tax.is_some() && OFFICE.is_match(&n.norm)
    });
    if let (Some(company), Some(office)) = (registered, office) {
        names[company].details.tax = names[office].details.tax.take();
    }
}

impl Name {
    /// Adds what another place of the same name says.
    fn add(
        &mut self,
        place: &Place,
        printed: String,
        role: Option<&'static str>,
        female: Option<bool>,
        details: Details,
    ) {
        if place.score > self.score {
            self.score = place.score;
            self.span = place.span.clone();
        }
        let written = |name: &str| name.chars().filter(|c| !c.is_ascii()).count();
        let printed = display(self.kind, &printed);
        if written(&printed) > written(&self.name) {
            self.name = printed;
        }
        self.ruled |= place.ruled;
        self.known |= place.known;
        self.role = stronger(self.role, role);
        self.female = self.female.or(female);
        let mine = &mut self.details;
        let differ = |a: &Option<String>, b: &Option<String>| matches!((a, b), (Some(a), Some(b)) if a != b && a.len() == b.len());
        self.several |= differ(&mine.personal, &details.personal)
            || matches!((mine.birth_year, details.birth_year), (Some(a), Some(b)) if a != b);
        mine.birth = mine.birth.or(details.birth);
        mine.birth_year = mine.birth_year.or(details.birth_year);
        mine.personal = mine.personal.take().or(details.personal);
        mine.tax = mine.tax.take().or(details.tax);
        mine.ward = mine.ward.take().or(details.ward);
        for (all, new) in [
            (&mut mine.phones, details.phones),
            (&mut mine.emails, details.emails),
        ] {
            let new: Vec<String> = new.into_iter().filter(|n| !all.contains(n)).collect();
            all.extend(new);
        }
    }
}

/// Roles that say the most come first.
const ROLES: [&str; 13] = [
    "party_a",
    "party_b",
    "seller",
    "buyer",
    "beneficiary",
    "subject",
    "issuer",
    "representative",
    "notary",
    "witness",
    "signer",
    "recipient",
    "mentioned",
];

fn stronger(a: Option<&'static str>, b: Option<&'static str>) -> Option<&'static str> {
    let rank = |r: &&str| ROLES.iter().position(|x| x == r).unwrap_or(ROLES.len());
    match (a, b) {
        (Some(a), Some(b)) => Some(if rank(&b) < rank(&a) { b } else { a }),
        (a, b) => a.or(b),
    }
}

/// What a name is to the paper, by the words before it and the part it stands in.
fn role(text: &Text, places: &[Place], place: &Place) -> Option<&'static str> {
    static LABELS: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
        [
            (r"(?:nguoi|don vi|ben|ten don vi) (?:mua|nhan chuyen)[a-z ]*(?:\([^)]*\))?\s*:?\s*(?:ong|ba)?\s*:?\s*$|khach hang\s*:?\s*(?:ong|ba)?\s*$", "buyer"),
            (r"(?:nguoi|don vi|ben) ban[a-z ]*(?:\([^)]*\))?\s*:?\s*(?:ong|ba)?\s*:?\s*$", "seller"),
            (r"cong chung vien\s*:?\s*$", "notary"),
            (r"lam chung[a-z ]*\s*:?\s*(?:ong|ba)?\s*$", "witness"),
            (r"(?:thu huong|thua ke)[a-z ]*\s*:?\s*(?:ong|ba)?\s*$", "beneficiary"),
            (r"dai dien[a-z ]*\s*:?\s*(?:ong|ba)?\s*:?\s*$", "representative"),
            (r"kinh (?:gui|moi)[a-z ]*\s*:?\s*(?:ong|ba|bac)?\s*$", "recipient"),
            (r"(?:ho,? (?:va )?(?:chu dem,? )?(?:va )?ten|ho ten)[a-z ]*\s*:?\s*$", "subject"),
        ]
        .into_iter()
        .map(|(p, role)| (Regex::new(p).expect("valid regex"), role))
        .collect()
    });
    let start = text.line(place.span.start).0;
    // A long name can go on in the next line.
    let end = text.line(place.span.end).1;
    let before = &text.plain[start..place.span.start];
    if let Some((_, role)) = LABELS.iter().find(|(label, _)| label.is_match(before)) {
        return Some(role);
    }
    let sides = relations::sides(text);
    if let Some(side) = relations::side_of(&sides, place.span.start) {
        // Of a side, its first name is the party; who acts for it has a label.
        let first = places
            .iter()
            .find(|p| p.span.start >= sides[side].start)
            .is_some_and(|p| p.span == place.span);
        if first {
            return Some(if side == 0 { "party_a" } else { "party_b" });
        }
    }
    let heading = text.plain[..start]
        .lines()
        .filter(|l| !l.trim().is_empty())
        .count()
        < 3;
    let alone = before.trim().is_empty() && text.plain[place.span.end..end].trim().is_empty();
    match place.kind {
        PartyKind::Organization if heading && alone => Some("issuer"),
        PartyKind::Person if alone && place.score >= 5.0 && !heading => Some("signer"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LETTER: &str = "SAO Y; Ngân hàng Hoa Mai Việt Nam\nNGÂN HÀNG HOA MAI VIỆT NAM\n\
        CỘNG HÒA XÃ HỘI CHỦ NGHĨA VIỆT NAM\nĐộc lập - Tự do - Hạnh phúc\n\
        Số: 12/2025/TT-NHHM Hà Nội, ngày 21 tháng 3 năm 2025\nTHÔNG TƯ\nVề việc mở tài khoản\n\
        Kính gửi: Ông Trần Văn Mít và Bà Lê Thị Na, số CCCD 001190000123, điện thoại 0912 345 678\n\
        Bên A: Công ty TNHH Sao Mai, đại diện: Ông Phạm Văn Ổi, Chức vụ: Giám đốc\n\
        Nơi nhận:\n- Lưu: VT.\nTHỐNG ĐỐC\nNguyễn Văn Bưởi";

    #[test]
    fn a_text_can_break_off_anywhere() {
        let none = Directory::default();
        for (at, _) in LETTER.match_indices(' ') {
            let broken = format!("{}\n{}", &LETTER[..at], &LETTER[at + 1..]);
            assert!(!read(&broken, &none).names.is_empty());
            read(&LETTER[..at], &none);
        }
    }

    #[test]
    fn the_head_and_the_foot_say_who_issued_it_and_who_signed_it() {
        let read = read(LETTER, &Directory::default());
        assert_eq!(read.paper_number(), Some("12/2025/TT-NHHM"));
        assert_eq!(read.day, NaiveDate::from_ymd_opt(2025, 3, 21));
        let of = |role| {
            let named = read.names.iter().filter(|n| n.role == Some(role));
            named.map(|n| n.name.as_str()).collect::<Vec<_>>()
        };
        assert_eq!(of("issuer"), ["Ngân hàng Hoa Mai Việt Nam"]);
        assert_eq!(of("signer"), ["Nguyễn Văn Bưởi"]);
    }

    #[test]
    fn the_code_of_a_registration_is_the_companys() {
        let read = read(
            "SỞ KẾ HOẠCH VÀ ĐẦU TƯ TỈNH HƯNG YÊN\nGIẤY CHỨNG NHẬN ĐĂNG KÝ DOANH NGHIỆP\n\
             Mã số doanh nghiệp: 0200638946\nTên công ty: CÔNG TY TNHH SAO MAI",
            &Directory::default(),
        );
        let codes: Vec<_> = read
            .names
            .iter()
            .map(|n| (n.name.as_str(), n.details.tax.as_deref()))
            .collect();
        assert_eq!(
            codes,
            [
                ("Sở Kế hoạch và Đầu tư tỉnh Hưng Yên", None),
                ("Công ty TNHH Sao Mai", Some("0200638946"))
            ]
        );
    }
}
