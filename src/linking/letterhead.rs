//! What a paper says of itself in its head and at its foot: what it is, who issued it, its
//! number and day, what it is about and who signed it. It goes by the form that Vietnamese
//! offices write in, which contracts, certificates and bills follow in part.
//!
//! What recognition made unreadable is left out: no number is better than a wrong one.

use std::ops::Range;
use std::sync::LazyLock;

use chrono::NaiveDate;
use regex::Regex;

use super::forms::{CODES, KINDS, OFFICES};
use super::orgs;
use super::persons::is_syllable;
use super::signature::signer;
use super::text::{norm, Text};

/// Lines the head can take up.
const HEAD_LINES: usize = 45;
const MAX_SUBJECT_LINES: usize = 7;
const MAX_SUBJECT_CHARS: usize = 600;
/// Longest heading that says what a paper is.
const MAX_KIND_WORDS: usize = 10;

pub(super) fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("valid regex")
}

/// A name with the place it was read from, in units of [`Text`].
#[derive(Debug, Clone, PartialEq)]
pub struct Named {
    pub name: String,
    pub span: Range<usize>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Letterhead {
    /// "Quyết định", "Công văn", "Giấy khai sinh".
    pub kind: Option<String>,
    pub issuer: Option<Named>,
    /// As printed: "2258/QĐ-TTg".
    pub number: Option<Named>,
    pub day: Option<NaiveDate>,
    /// What it is about, in its own words.
    pub subject: Option<String>,
    pub signer: Option<Named>,
    /// The head has a day that cannot be read: another one in the text is not it.
    pub day_unreadable: bool,
    /// Written in the form of an office, with a number that says of what kind it is. The dates in
    /// such a paper are those of others that it cites.
    pub official: bool,
}

const MERGED: &str = "Văn bản hợp nhất";
const LETTER: &str = "Công văn";

/// Headings that say more than one word what a paper is: "GIẤY CHỨNG NHẬN KẾT HÔN".
static LONG_KIND: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"^(?:hop dong|phu luc hop dong|giay|phieu|hoa don|bien ban|bien lai|don |danh sach|so ho khau|so bao hiem|so kham|so tiet kiem|so tay|bang ke|bang luong|bang diem|bang tot nghiep|bang khen|bang cu nhan|chung chi|chung nhan|chung tu|hoc ba|to khai|ban cam ket|ban an|ban ke|ban ve|ban sao|thoa thuan|thu moi|thu ngo|ly lich|so yeu ly lich|sao ke|uy nhiem chi|bao gia|ket qua|di chuc|vi bang|trich luc|can cuoc|the |don$)",
    )
});
/// Where the text of a paper begins.
static BODY: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"^\W*(?:can cu|dieu 1\b|chuong i\b|phan i\b|kinh gui|xet |theo de nghi|thuc hien |hom nay|ho,? (?:va|chu dem|ten)|ho ten|ben a\b|toi (?:la|ten))",
    )
});
/// "THỦ TƯỚNG CHÍNH PHỦ điện:", over those a telegram goes to.
static ADDRESSED: LazyLock<Regex> = LazyLock::new(|| regex(r"^\W*[a-z ]{4,60} dien\s*:\s*$"));
/// Lines a digital signature or a scanner adds.
static STAMP: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"ky boi|nguoi ky\s*;?:|thoi gia[nm]? ky|e?mail\s*:|co quan(?: phat hanh)?\s*:|\+?07:00|@[a-z]+\.|^\W*sao y\b|--- page break",
    )
});
/// What other columns and stamps leave in a line of the head.
static BETWEEN: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?x)
        [cg]?ong\ ho[ao]\ xa\ h[oa]i\ ch[uo]\ ng[hn]ia\ viet\ na[mn]
      | doc\ lap\s*\W?\s*tu\ do\s*\W?\s*hanh\ phuc
      | [cg]?[oc]n?g?\ th?ong\ t[il]n\ dien\ tu\ ch[il]nh\ phu
      | ^\W*d?en\ +(?:g\S{0,3}|s[o0]\S{0,3})(?:[\s.:]+|$)
      | (?:thuong|h[ou]a)\ +(?:khan|toc)",
    )
});
/// The day a paper came in, stamped over the head.
static RECEIVED: LazyLock<Regex> =
    LazyLock::new(|| regex(r"^\W*n[a-z]{0,3}[ay][a-z]?\W[^a-z]*[a-z]?[^a-z]*$|^\W*so den"));
static NUMBER: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"^\W*(?:(?:bo )?luat |phap lenh |nghi quyet )?so(?: cong chung| hop dong| hoa don| van ban| quyet dinh| phieu| chung thuc)?(?:\s*[:;]\s*(\S{1,10}(?:\s\S{1,4})?\s*/\s*\S+|\S+)|[ .]+(\d\S{0,9}\s*/\s*\S+))",
    )
});
/// A number that can be read: figures first, then what the office adds to them.
static READABLE: LazyLock<Regex> =
    LazyLock::new(|| regex(r"^\d{1,12}[a-z]?(?:/[a-z0-9][a-z0-9.,&-]*)*$"));
/// The letters of a number that follow the figures and the year.
static CODE: LazyLock<Regex> =
    LazyLock::new(|| regex(r"/(?:(?:19|20)\d\d/)?([a-z][a-z0-9]*)(?:[-/.]([a-z][a-z0-9.&-]*))?$"));
const DAY: &str = r"ngay\s*(\S{1,4}?)\s*thang\s*(\S{1,4}?)[\s,-]*nam\s*((?:19|20)\d{2})";
/// "Hà Nội, ngày 21 tháng 12 năm 2026".
static PLACE_AND_DAY: LazyLock<Regex> = LazyLock::new(|| {
    regex(&format!(
        r"(?:^|[^a-z])[a-z][a-z. ]{{1,30}}[,.]\s*{DAY}|^\W*{DAY}"
    ))
});
static UNREADABLE_DAY: LazyLock<Regex> = LazyLock::new(|| {
    regex(r"[a-z]\s?[,.]\s*nga?y.{0,10}(?:thang|/).{0,10}nam|^\W*ngay.{0,10}thang.{0,10}nam")
});
static OF_ANOTHER: LazyLock<Regex> = LazyLock::new(|| regex(r"^ngay .*nam \d{4} cua "));
/// The day a law was passed, which is all it says of its day.
static PASSED: LazyLock<Regex> = LazyLock::new(|| regex(&format!(r"thong\s+qua\s+{DAY}")));

/// The words an office's name starts with, in the head of a paper.
static OFFICE: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"^(?:thu tuong|chu tich|chinh phu|quoc hoi|uy ban|ubnd|hoi dong|hdnd|bo |so |van phong|tong cuc|cuc|chi cuc|vu |truong|dai hoc|hoc vien|tong cong ty|cong ty|cty|ngan hang|benh vien|trung tam|vien |ban |toa an|tand|vien kiem sat|phong|khoa|kho bac|bao hiem|tinh uy|thanh uy|huyen uy|dang |hiep hoi|hoi |lien doan|tap doan|chi nhanh|cong an|doan |kiem toan|thanh tra|quy |nha |tram |to chuc|hop tac xa|doanh nghiep|dien luc|buu dien|bo tu lenh|quan )",
    )
});
/// Parts of an office that mean little without it.
static PART: LazyLock<Regex> =
    LazyLock::new(|| regex(r"^(?:phong (?:dang ky|kham|ban)|phong|khoa|to|bo phan) "));
/// The paper's lines and what is left of its head without stamps and motto.
struct Head<'t, 'a> {
    text: &'t Text<'a>,
    parts: Vec<Range<usize>>,
    /// The parts that come after a line drawn across the page.
    ruled: Vec<usize>,
    /// Letters in a full line of the page.
    width: usize,
    motto: bool,
}

impl Head<'_, '_> {
    fn plain(&self, part: usize) -> &str {
        &self.text.plain[self.parts[part].clone()]
    }

    fn capitals(&self, part: usize) -> bool {
        capitals(self.text, &self.parts[part])
    }

    fn printed(&self, part: usize) -> String {
        self.text
            .words(self.parts[part].start, self.parts[part].end)
    }
}

pub(super) fn capitals(text: &Text, span: &Range<usize>) -> bool {
    let letters = span.clone().filter(|i| text.letter(*i));
    let small = letters.clone().filter(|i| !text.upper(*i)).count();
    // Recognition takes a capital for a small letter now and then.
    small * 12 <= letters.count()
}

/// `span` without the signs at its ends.
pub(super) fn trimmed(text: &Text, span: Range<usize>) -> Range<usize> {
    let is_sign =
        |i: &usize| !text.plain.as_bytes()[*i].is_ascii_alphanumeric() && !text.letter(*i);
    let start = span.start + span.clone().take_while(is_sign).count();
    let end = span.end - (start..span.end).rev().take_while(is_sign).count();
    start..end
}

/// What is left of one line without the other column's motto and the stamps.
fn parts_of(text: &Text, line: Range<usize>) -> Vec<Range<usize>> {
    let plain = &text.plain[line.clone()];
    let mut parts = Vec::new();
    let mut from = 0;
    for between in BETWEEN.find_iter(plain) {
        parts.push(from..between.start());
        from = between.end();
    }
    parts.push(from..plain.len());
    let whole = |p: Range<usize>| trimmed(text, line.start + p.start..line.start + p.end);
    parts
        .into_iter()
        .flat_map(|p| columns(text, whole(p)))
        .filter(|p| tells(&text.plain[p.clone()]))
        .collect()
}

/// The day, or a heading such as "CÔNG ĐIỆN", on one line with something else is of the other
/// column. It comes first, so that the lines before and after stay together.
fn columns(text: &Text, part: Range<usize>) -> Vec<Range<usize>> {
    static DAY_BESIDE: LazyLock<Regex> = LazyLock::new(|| regex(r",\s*nga?y\s.*nam\s*20\d\d$"));
    let plain = &text.plain[part.clone()];
    let written = |w: &Range<usize>| {
        let small = w.clone().skip(1).any(|i| text.letter(i) && !text.upper(i));
        text.upper(w.start) && small
    };
    let day = DAY_BESIDE.find(plain).map(|day| {
        // The place before it: "Hà Nội", after a name in capitals or a wide gap.
        let mut start = day.start();
        while let Some(word) = plain[..start].trim_end().rsplit(' ').next() {
            let end = plain[..start].trim_end().len();
            let from = end - word.len();
            let near = start == day.start() || start - end == 1;
            if word.is_empty() || !near || !written(&(part.start + from..part.start + end)) {
                break;
            }
            start = from;
        }
        start
    });
    let heading = || {
        let is_last = |k: &&(&str, &str)| {
            let before = plain
                .strip_suffix(k.0)
                .filter(|b| k.0.contains(' ') && b.ends_with(' '));
            before.is_some_and(|before| {
                let at = part.start + before.len();
                capitals(text, &(at..part.end)) && !capitals(text, &(part.start..at))
            })
        };
        KINDS.iter().find(is_last).map(|k| plain.len() - k.0.len())
    };
    match day.or_else(heading).filter(|at| *at > 0) {
        Some(at) => {
            let at = part.start + at;
            vec![at..part.end, trimmed(text, part.start..at)]
        }
        None => vec![part],
    }
}

/// Whether a piece of the head is more than what a stamp or a scribble leaves.
fn tells(plain: &str) -> bool {
    let letters = plain.bytes().filter(u8::is_ascii_alphabetic).count();
    let one_word = !plain.contains(' ');
    let is_kind = KINDS.iter().any(|(kind, _)| *kind == plain);
    is_kind
        || NUMBER.is_match(plain)
        || letters >= 5 && !(one_word && letters < 7) && !RECEIVED.is_match(plain)
}

fn head<'t, 'a>(text: &'t Text<'a>, lines: &[Range<usize>]) -> Head<'t, 'a> {
    static RULE: LazyLock<Regex> = LazyLock::new(|| regex(r"^\s*[_-]{5,}\s*$"));
    let mut parts = Vec::new();
    let mut ruled = Vec::new();
    let mut motto = false;
    let mut widths: Vec<usize> = lines
        .iter()
        .map(|l| trimmed(text, l.clone()).len())
        .collect();
    widths.sort_unstable_by(|a, b| b.cmp(a));
    for line in lines.iter().take(HEAD_LINES) {
        let plain = &text.plain[line.clone()];
        if RULE.is_match(plain) {
            ruled.push(parts.len());
        }
        motto |= plain.contains("hanh phuc") || plain.contains("chu nghia viet nam");
        if STAMP.is_match(plain) {
            continue;
        }
        if ADDRESSED.is_match(plain) {
            break;
        }
        let rest = parts_of(text, line.clone());
        // "thực hiện …" in small letters goes on from the line above.
        let begins =
            |p: &Range<usize>| text.upper(p.start) && BODY.is_match(&text.plain[p.clone()]);
        let body = rest.iter().position(begins);
        let kept = body.unwrap_or(rest.len());
        parts.extend_from_slice(&rest[..kept]);
        if body.is_some() && !parts.is_empty() {
            break;
        }
    }
    Head {
        text,
        parts,
        ruled,
        width: widths.get(widths.len() / 20).copied().unwrap_or(0),
        motto,
    }
}

/// The number, its letters in plain form, where it stands and whether it can be read.
#[derive(Clone)]
struct Number {
    part: usize,
    span: Range<usize>,
    printed: String,
    plain: String,
}

impl Number {
    fn readable(&self) -> bool {
        let figures = self.printed.split('/').next().unwrap_or_default();
        READABLE.is_match(&self.plain) && figures.is_ascii()
    }

    /// "qd" and "ttg" of "2258/QĐ-TTg".
    fn code(&self) -> Option<(&str, Option<&str>)> {
        let c = CODE.captures(&self.plain)?;
        let part = |i| c.get(i).map(|m| &self.plain[m.range()]);
        Some((part(1)?, part(2)))
    }
}

fn number(head: &Head) -> Option<Number> {
    (0..head.parts.len()).find_map(|part| {
        let c = NUMBER.captures(head.plain(part))?;
        let found = c.get(1).or(c.get(2))?;
        let at = head.parts[part].start;
        let end = found
            .as_str()
            .trim_end_matches(['.', ',', ';', ':', '-', '/'])
            .len();
        let span = at + found.start()..at + found.start() + end;
        let printed = head.text.words(span.start, span.end);
        let printed: String = printed.split_whitespace().collect();
        let printed = filled_in(head, &span, printed);
        Some(Number {
            part,
            span,
            plain: norm(&printed),
            printed,
        })
    })
}

/// The figures typed over the dots of "Số: ……/2026/TT-BTC", which come out in the line below.
fn filled_in(head: &Head, span: &Range<usize>, printed: String) -> String {
    static FIGURES: LazyLock<Regex> = LazyLock::new(|| regex(r"^\s*(\d{1,5})(?:\s{2}|\s*$)"));
    let rest = printed.trim_start_matches(|c: char| !c.is_alphanumeric() && c != '/');
    if !rest.starts_with('/') || rest.len() == printed.len() {
        return printed;
    }
    let below = head.text.line(span.end).1 + 1;
    let line = head.text.plain.get(below..).and_then(|t| t.lines().next());
    match line.and_then(|line| FIGURES.captures(line)) {
        Some(c) => format!("{}{rest}", &c[1]),
        None => printed,
    }
}

/// The heading that says what the paper is, and what that is called.
fn heading(head: &Head) -> Option<(usize, String, bool)> {
    let one_of_the_kinds = |plain: &str| {
        let is = |k: &&(&str, &str)| {
            plain.strip_prefix(k.0).is_some_and(|rest| {
                rest.trim_matches(|c: char| !c.is_ascii_alphanumeric())
                    .is_empty()
            })
        };
        KINDS.iter().find(is).map(|(_, kind)| (*kind).to_string())
    };
    (0..head.parts.len())
        .filter(|part| head.capitals(*part))
        .find_map(|part| {
            let plain = head.plain(part);
            if let Some(kind) = one_of_the_kinds(plain) {
                return Some((part, kind, true));
            }
            let words = plain.split_whitespace().count();
            (LONG_KIND.is_match(plain) && words <= MAX_KIND_WORDS)
                .then(|| (part, in_a_sentence(&head.printed(part)), false))
        })
}

/// A heading in capitals as it is written in a sentence. What is no word stays as it is.
fn in_a_sentence(printed: &str) -> String {
    let printed = printed.split(['(', ':']).next().unwrap_or(printed).trim();
    let word = |w: &str| {
        let plain = norm(w);
        let bare = plain.trim_matches(|c: char| !c.is_ascii_alphanumeric());
        if is_syllable(bare) {
            w.to_lowercase()
        } else {
            w.to_string()
        }
    };
    let words: Vec<String> = printed.split_whitespace().map(word).collect();
    capitalised(&words.join(" "))
}

pub(super) fn capitalised(sentence: &str) -> String {
    let mut chars = sentence.chars();
    let first = chars.next().map(|c| c.to_uppercase().to_string());
    first.unwrap_or_default() + chars.as_str()
}

fn kind(head: &Head, number: Option<&Number>, heading: Option<&str>) -> Option<String> {
    let code = number.and_then(Number::code);
    if code.is_some_and(|(kind, _)| kind == "vbhn") {
        return Some(MERGED.into());
    }
    if let Some(heading) = heading {
        return Some(heading.into());
    }
    let known = code.and_then(|(letters, _)| CODES.iter().find(|(c, _)| *c == letters));
    if let Some((_, kind)) = known {
        return Some((*kind).to_string());
    }
    let about = (0..head.parts.len()).any(|p| ABOUT.is_match(head.plain(p)));
    let from_an_office =
        number.is_some() && about || code.is_some_and(|(_, office)| office.is_some());
    (from_an_office && head.motto).then(|| LETTER.into())
}

/// "V/v", before what a letter is about.
static ABOUT: LazyLock<Regex> = LazyLock::new(|| regex(r"^\W*v\s?/\s?v[:.]?\s+"));

/// What the paper is about: under the heading, or after "V/v" in a letter.
fn subject(head: &Head, kind: Option<&str>, heading: Option<usize>) -> Option<String> {
    let letter = (0..head.parts.len()).find(|p| ABOUT.is_match(head.plain(*p)));
    let first = letter.or_else(|| heading.map(|h| h + 1))?;
    let shouted =
        letter.is_none() && matches!(kind, Some("Luật" | "Bộ luật" | "Pháp lệnh" | MERGED));
    let merged = kind == Some(MERGED);
    let goes_on = |part: &usize| {
        let plain = head.plain(*part);
        if *part > first && (text_begins(head, *part) || merged && CITED.is_match(plain)) {
            return false;
        }
        // "ngày 27 tháng 02 năm 2026 của …" goes on about another paper.
        let day = !OF_ANOTHER.is_match(plain)
            && (PLACE_AND_DAY.is_match(plain) || UNREADABLE_DAY.is_match(plain));
        let another = !NUMBER.is_match(plain) && !day;
        another && (!head.capitals(*part) || shouted && !OFFICE.is_match(plain))
    };
    let lines: Vec<String> = (first..head.parts.len())
        .take(MAX_SUBJECT_LINES)
        .take_while(goes_on)
        .map(|part| match head.capitals(part) {
            true => head.printed(part).to_lowercase(),
            false => head.printed(part),
        })
        .collect();
    let mut said = lines.join(" ");
    if letter.is_some() {
        let after = said
            .char_indices()
            .filter(|(_, c)| c.is_whitespace())
            .nth(0)?
            .0;
        said = said[after..].trim_start().to_string();
    }
    let said = without_note(said.trim_end_matches(['.', ',', ';', ' ']));
    let cut: String = capitalised(said).chars().take(MAX_SUBJECT_CHARS).collect();
    (cut.split_whitespace().count() >= 2).then_some(cut)
}

/// The papers a merged text was made of, named under what it is about.
static CITED: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"^(?:quyet dinh|thong tu|nghi dinh|nghi quyet|luat|phap lenh|chi thi)\b.{0,60} so \S+.*(?: ngay|$)",
    )
});

/// Whether the text of the paper starts in this part: under a line drawn below what it is about,
/// or with a sentence that fills the page.
fn text_begins(head: &Head, part: usize) -> bool {
    static OPEN: LazyLock<Regex> =
        LazyLock::new(|| regex(r"(?:,| (?:cua|va|ve|tai|so|cho|voi|trong|theo|do|cac|ngay))$"));
    let span = &head.parts[part];
    let above = &head.text.plain[head.parts[part - 1].clone()];
    head.ruled.contains(&part)
        || head.text.upper(span.start) && span.len() * 10 > head.width * 9 && !OPEN.is_match(above)
}

/// Without the figure of a footnote at the end: "trong tình hình mới1".
fn without_note(said: &str) -> &str {
    let bare = said.trim_end_matches(|c: char| c.is_ascii_digit());
    match bare.ends_with(char::is_lowercase) {
        true => bare,
        false => said,
    }
}

/// The office that the letters of the number stand for.
fn issuer_by_number(head: &Head, number: &Number) -> Option<Named> {
    let (_, office) = number.code()?;
    let letters = office?.rsplit('-').next()?;
    let named = |name: String| Named {
        name,
        span: number.span.clone(),
    };
    if let Some((_, name)) = OFFICES.iter().find(|(code, _)| *code == letters) {
        return Some(named((*name).to_string()));
    }
    let office = match letters {
        "hdnd" => "Hội đồng nhân dân",
        "ubnd" | "ctubnd" => "Ủy ban nhân dân",
        _ => return None,
    };
    static PLACE: LazyLock<Regex> = LazyLock::new(|| regex(r"([a-z][a-z ]{1,30}?)\s*,\s*nga?y\b"));
    let place = (0..head.parts.len()).find_map(|part| {
        let place = PLACE.captures(head.plain(part))?.get(1)?;
        let at = head.parts[part].start;
        Some(head.text.words(at + place.start(), at + place.end()))
    })?;
    // The number can stand on the same line before it.
    let words: Vec<&str> = place.split(' ').collect();
    let levels = [("thanh pho", "thành phố"), ("tinh", "tỉnh")];
    (0..words.len()).find_map(|from| {
        let place = words[from..].join(" ");
        let (_, level) = levels.iter().find(|(level, _)| {
            let wanted = format!("nhan dan {level} {}", norm(&place));
            head.text.plain.contains(&wanted)
        })?;
        Some(named(format!("{office} {level} {place}")))
    })
}

/// Whose paper it is: the last office named in capitals above the number and the heading.
fn issuer(head: &Head, before: usize) -> Option<Named> {
    let mut offices: Vec<Range<usize>> = Vec::new();
    for part in (0..before).filter(|p| head.capitals(*p)) {
        let span = head.parts[part].clone();
        // "… TIỀN LƯƠNG, / BẢO HIỂM XÃ HỘI" is one office.
        let above = offices
            .last()
            .map(|o| &head.text.plain[o.start..span.start]);
        let goes_on = above.is_some_and(|a| {
            let a = a.trim_end();
            a.ends_with(',') || a.ends_with(" va") || a.ends_with(" cua")
        });
        if OFFICE.is_match(head.plain(part)) && !goes_on {
            offices.push(span);
        } else if let Some(office) = offices.last_mut() {
            // The second line of a long name.
            office.end = span.end;
        }
    }
    let part = offices.last().filter(|_| offices.len() > 1);
    if part.is_some_and(|p| PART.is_match(&head.text.plain[p.clone()])) {
        offices.pop();
    }
    let span = offices.pop()?;
    let pieces: Vec<String> = (0..before)
        .filter(|p| {
            head.capitals(*p)
                && span.start <= head.parts[*p].start
                && head.parts[*p].end <= span.end
        })
        .map(|p| {
            let comma = head.text.plain[head.parts[p].end..].starts_with(',');
            head.printed(p) + if comma { "," } else { "" }
        })
        .collect();
    let printed = pieces.join(" ");
    // A sign between the columns read as a letter.
    let printed = printed.trim_end_matches(|c: char| !c.is_alphanumeric());
    let printed = match printed.rsplit_once(' ') {
        Some((name, "J" | "I" | "L" | "T")) => name,
        _ => printed,
    };
    // The rest of a committee's name says what it is for, and is no name.
    let name = match printed.to_lowercase().strip_prefix("ban chỉ đạo ") {
        Some(rest) => format!("Ban Chỉ đạo {}", with_known_names(rest)),
        None => orgs::display(&printed.to_uppercase()),
    };
    Some(Named { name, span })
}

fn with_known_names(small: &str) -> String {
    const KNOWN: [(&str, &str); 4] = [
        ("trung ương", "Trung ương"),
        ("chính phủ", "Chính phủ"),
        ("việt nam", "Việt Nam"),
        ("quốc gia", "Quốc gia"),
    ];
    let named = |said: String, (small, name): &(&str, &str)| said.replace(small, name);
    KNOWN.iter().fold(small.to_string(), named)
}

/// A day as printed. A figure lost at the edge of a handwritten one ("2tháng") makes it another
/// day, so one that touches the next word is not believed.
fn day_of(plain: &str, c: &regex::Captures) -> Option<NaiveDate> {
    let groups: Vec<regex::Match> = c.iter().skip(1).flatten().collect();
    let [day, month, year] = groups.as_slice() else {
        return None;
    };
    let whole = |m: &regex::Match| {
        let loose = !plain[m.end()..].starts_with(|c: char| c.is_ascii_alphabetic());
        m.len() == 2 || loose
    };
    if !whole(day) || !whole(month) {
        return None;
    }
    NaiveDate::from_ymd_opt(
        year.as_str().parse().ok()?,
        month.as_str().parse().ok()?,
        day.as_str().parse().ok()?,
    )
}

/// The day in the head, or that it has one nobody can read.
fn day(head: &Head, text: &Text, lines: &[Range<usize>]) -> (Option<NaiveDate>, bool) {
    for part in 0..head.parts.len() {
        let plain = head.plain(part);
        if let Some(c) = PLACE_AND_DAY.captures(plain) {
            let day = day_of(plain, &c);
            return (day, day.is_none());
        }
        if UNREADABLE_DAY.is_match(plain) {
            return (None, true);
        }
    }
    let elsewhere = lines.iter().find_map(|line| {
        let plain = &text.plain[line.clone()];
        let c = PLACE_AND_DAY.captures(plain)?;
        // At the start of its line, not in a sentence.
        (c.get(0)?.start() <= 1 && !STAMP.is_match(plain)).then(|| day_of(plain, &c))?
    });
    let passed = || {
        let c = PASSED.captures(&text.plain)?;
        day_of(&text.plain, &c)
    };
    (elsewhere.or_else(passed), false)
}

/// The day of the first digital signature. The paper is not of a later day.
fn signed_on(text: &Text, lines: &[Range<usize>]) -> Option<NaiveDate> {
    static SIGNED: LazyLock<Regex> = LazyLock::new(|| {
        regex(r"ky\s*:?\s*(?:(\d{1,2})[./](\d{1,2})[./](20\d\d)|(20\d\d)-(\d\d)-(\d\d))")
    });
    let days = lines.iter().take(HEAD_LINES).filter_map(|line| {
        let c = SIGNED.captures(&text.plain[line.clone()])?;
        let figure = |i: usize| c.get(i).and_then(|m| m.as_str().parse::<u32>().ok());
        let (day, month, year) = match figure(4) {
            Some(year) => (figure(6)?, figure(5)?, year),
            None => (figure(1)?, figure(2)?, figure(3)?),
        };
        NaiveDate::from_ymd_opt(year as i32, month, day)
    });
    days.min()
}

impl From<Number> for Named {
    fn from(number: Number) -> Self {
        Self {
            name: number.printed,
            span: number.span,
        }
    }
}

/// The number and day in type over what is attached to the paper: "(Kèm theo Quyết định số
/// 2258/QĐ-TTg ngày 21 tháng 12 năm 2026 …)". In the head they are often written by hand.
fn attached(text: &Text, number: Option<&Number>) -> Option<(Named, Option<NaiveDate>)> {
    static ATTACHED: LazyLock<Regex> = LazyLock::new(|| {
        regex(&format!(
            r"(\(\s*(?:ban\s+hanh\s+)?kem\s+theo\s+)?(?:quyet dinh|thong tu|nghi dinh|nghi quyet|cong van|van ban|ke hoach|thong bao|chi thi|to trinh)\s+so\s*:?\s*(\S+)\s+{DAY}([^().;]{{0,80}}\))?"
        ))
    });
    let number = number?;
    let (letters, office) = number.code()?;
    ATTACHED.captures_iter(&text.plain).find_map(|c| {
        if c.get(1).is_none() && c.get(6).is_none() {
            return None;
        }
        let found = c.get(2)?;
        let printed = text.words(found.start(), found.end());
        let other = Number {
            part: number.part,
            span: found.range(),
            plain: norm(&printed),
            printed,
        };
        let same = other.readable()
            && other.code() == Some((letters, office))
            && alike(&other.plain, &number.plain, number.readable());
        let day = || {
            let (d, m, y) = (c.get(3)?, c.get(4)?, c.get(5)?);
            NaiveDate::from_ymd_opt(
                y.as_str().parse().ok()?,
                m.as_str().parse().ok()?,
                d.as_str().parse().ok()?,
            )
        };
        same.then(|| (other.clone().into(), day()))
    })
}

/// Whether two numbers can be one that was read twice: as long, and one figure apart at most
/// when both can be read.
fn alike(a: &str, b: &str, both_readable: bool) -> bool {
    let apart = a.bytes().zip(b.bytes()).filter(|(a, b)| a != b).count();
    !both_readable || a.len() == b.len() && apart <= 1
}

pub fn read(text: &Text) -> Letterhead {
    let lines = text.printed_lines();
    let head = head(text, &lines);
    let number = number(&head);
    let heading = heading(&head);
    let kind = kind(
        &head,
        number.as_ref(),
        heading.as_ref().map(|h| h.1.as_str()),
    );
    let top = [
        number.as_ref().map(|n| n.part),
        heading.as_ref().map(|h| h.0),
    ];
    let before = top.into_iter().flatten().min().unwrap_or(0);
    let about = heading.as_ref().filter(|h| h.2).map(|h| h.0);
    let (day, day_unreadable) = day(&head, text, &lines);
    let signed = signed_on(text, &lines);
    let too_late = day.is_some_and(|day| signed.is_some_and(|signed| day > signed));
    let attached = attached(text, number.as_ref());
    let (day, day_unreadable) = match attached.as_ref().and_then(|a| a.1) {
        Some(day) => (Some(day), false),
        None => (day.filter(|_| !too_late), day_unreadable || too_late),
    };
    let official = head.motto && number.as_ref().is_some_and(|n| n.code().is_some());
    let printed = number.clone().filter(Number::readable).map(Named::from);
    let body = head.parts.last().map_or(0, |last| {
        lines.iter().position(|l| l.start > last.end).unwrap_or(0)
    });
    Letterhead {
        issuer: issuer(&head, before).or_else(|| issuer_by_number(&head, number.as_ref()?)),
        subject: subject(&head, kind.as_deref(), about),
        kind,
        number: attached.map(|a| a.0).or(printed),
        day,
        day_unreadable,
        official,
        signer: signer(text, &lines, body),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_text(raw: &str) -> Letterhead {
        read(&Text::new(raw))
    }

    fn name(named: &Option<Named>) -> Option<&str> {
        named.as_ref().map(|n| n.name.as_str())
    }

    const DECISION: &str = "\
ỦY BAN NHÂN DÂN                    CỘNG HÒA XÃ HỘI CHỦ NGHĨA VIỆT NAM
TỈNH SAO MAI                             Độc lập - Tự do - Hạnh phúc
Số: 1204/QĐ-UBND                   Sao Mai, ngày 07 tháng 5 năm 2025
                    QUYẾT ĐỊNH
     Về việc phê duyệt kế hoạch trồng cây xanh
              tại các trường học năm 2025
Căn cứ Luật Tổ chức chính quyền địa phương ngày 19 tháng 6 năm 2015;
Căn cứ Nghị định số 63/2010/NĐ-CP ngày 08 tháng 6 năm 2010 của Chính phủ;
Điều 1. Phê duyệt kế hoạch.
Nơi nhận:                                   TM. ỦY BAN NHÂN DÂN
- Như Điều 3;                                    CHỦ TỊCH
- Sở Tài chính;
- Lưu: VT.                                    Nguyễn Văn Bưởi
";

    #[test]
    fn a_decision_says_what_it_is_who_issued_it_and_who_signed_it() {
        let head = read_text(DECISION);
        assert_eq!(head.kind.as_deref(), Some("Quyết định"));
        assert_eq!(name(&head.issuer), Some("Ủy ban nhân dân tỉnh Sao Mai"));
        assert_eq!(name(&head.number), Some("1204/QĐ-UBND"));
        assert_eq!(head.day, NaiveDate::from_ymd_opt(2025, 5, 7));
        assert_eq!(
            head.subject.as_deref(),
            Some("Về việc phê duyệt kế hoạch trồng cây xanh tại các trường học năm 2025")
        );
        assert_eq!(name(&head.signer), Some("Nguyễn Văn Bưởi"));
        assert!(head.official);
    }

    #[test]
    fn the_number_stands_where_the_text_says() {
        let text = Text::new(DECISION);
        let number = read(&text).number.unwrap();
        assert_eq!(
            text.words(number.span.start, number.span.end),
            "1204/QĐ-UBND"
        );
    }

    #[test]
    fn a_letter_has_no_heading_and_is_about_what_follows_v_v() {
        let head = read_text(
            "SỞ XÂY DỰNG TỈNH SAO MAI\nCỘNG HÒA XÃ HỘI CHỦ NGHĨA VIỆT NAM\n\
             Độc lập - Tự do - Hạnh phúc\nSố: 88/SXD-QLN\nSao Mai, ngày 3 tháng 2 năm 2024\n\
             V/v trả lời đơn xin cấp phép sửa nhà\nKính gửi: Ông Trần Văn Mít\n",
        );
        assert_eq!(head.kind.as_deref(), Some("Công văn"));
        assert_eq!(name(&head.issuer), Some("Sở Xây dựng tỉnh Sao Mai"));
        assert_eq!(
            head.subject.as_deref(),
            Some("Trả lời đơn xin cấp phép sửa nhà")
        );
        assert_eq!(head.day, NaiveDate::from_ymd_opt(2024, 2, 3));
    }

    #[test]
    fn what_cannot_be_read_is_left_out_and_not_taken_from_a_cited_paper() {
        let head = read_text(
            &DECISION
                .replace("1204/QĐ", "1Z x4/QĐ")
                .replace("ngày 07 tháng", "ngày M tháng"),
        );
        assert_eq!(head.number, None);
        assert_eq!(head.day, None);
        assert!(head.day_unreadable);
    }

    #[test]
    fn type_over_an_annex_corrects_a_handwritten_number_and_day() {
        let text = DECISION
            .replace("1204/QĐ", "1209/QĐ")
            .replace("ngày 07 tháng 5", "ngày M tháng 5")
            + "KẾ HOẠCH\n(Kèm theo Quyết định số 1204/QĐ-UBND ngày 07 tháng 5 năm 2025 của Ủy ban nhân dân tỉnh)\n";
        let head = read_text(&text);
        assert_eq!(name(&head.number), Some("1204/QĐ-UBND"));
        assert_eq!(head.day, NaiveDate::from_ymd_opt(2025, 5, 7));
        assert!(!head.day_unreadable);
    }

    #[test]
    fn a_day_after_the_digital_signature_is_misread() {
        let text = format!("Thời gian ký: 07.05.2025 10:00:00 +07:00\n{DECISION}");
        assert!(read_text(&text).day.is_some());
        let text = text.replace("ngày 07 tháng", "ngày 27 tháng");
        assert_eq!(read_text(&text).day, None);
    }

    #[test]
    fn a_merged_text_goes_by_its_number_and_not_by_the_papers_it_merges() {
        let head = read_text(
            "CỘNG HÒA XÃ HỘI CHỦ NGHĨA VIỆT NAM\nVĂN BẢN HỢP NHẤT   Độc lập - Tự do - Hạnh phúc\n\
             Số: 05    /2025/VBHN-TT-BYT     Hà Nội, ngày 12 tháng 3 năm 2025\nTHÔNG TƯ\n\
             Quy định về tủ thuốc của trường học\n\
             Thông tư số 01/2020/TT-BYT ngày 02 tháng 01 năm 2020 của Bộ trưởng\n\
             Bộ Y tế quy định về tủ thuốc của trường học, được sửa đổi bởi:\nCăn cứ Luật Dược;\n",
        );
        assert_eq!(head.kind.as_deref(), Some("Văn bản hợp nhất"));
        assert_eq!(name(&head.issuer), Some("Bộ Y tế"));
        assert_eq!(name(&head.number), Some("05/2025/VBHN-TT-BYT"));
        assert_eq!(
            head.subject.as_deref(),
            Some("Quy định về tủ thuốc của trường học")
        );
    }

    #[test]
    fn a_council_goes_by_the_place_in_the_line_with_the_day() {
        let head = read_text(
            "CỘNG HÒA XÃ HỘI CHỦ NGHĨA VIỆT NAM\nĐộc lập - Tự do - Hạnh phúc\n\
             Số: 03/2025/VBHN-NQ-HĐND Sao Mai, ngày 12 tháng 3 năm 2025\nNGHỊ QUYẾT\n\
             Quy định về học phí\nCăn cứ Nghị quyết của Hội đồng nhân dân tỉnh Sao Mai;\n",
        );
        assert_eq!(name(&head.issuer), Some("Hội đồng nhân dân tỉnh Sao Mai"));
    }

    #[test]
    fn the_text_under_a_full_line_or_a_footnote_is_not_what_it_is_about() {
        let head = read_text(
            "THỦ TƯỚNG CHÍNH PHỦ       CỘNG HÒA XÃ HỘI CHỦ NGHĨA VIỆT NAM\n\
             Số: 12/CT-TTg             Độc lập - Tự do - Hạnh phúc\n\
             Hà Nội, ngày 15 tháng 12 năm 2025\nCHỈ THỊ\nVề tiết kiệm điện trong tình hình mới1\n\
             Những năm qua, các bộ, ngành và địa phương đã có nhiều cố gắng để dùng điện\n\
             tiết kiệm hơn, nhưng kết quả chưa đều giữa các vùng và còn phải làm nhiều hơn.\n",
        );
        assert_eq!(
            head.subject.as_deref(),
            Some("Về tiết kiệm điện trong tình hình mới")
        );
    }

    #[test]
    fn what_stands_on_one_line_with_another_column_is_told_apart() {
        let head = read_text(
            "BAN CHỈ ĐẠO TRỒNG CÂY,  CỘNG HÒA XÃ HỘI CHỦ NGHĨA VIỆT NAM\n\
             BẢO VỆ RỪNG VÀ\nQUẢN LÝ NGUỒN NƯỚC CỦA CHÍNH PHỦ Hà Nội, ngày 5 tháng 9 năm 2025\n\
             Số: ……/CĐ-TTg\n   53\n\
             HỎA TỐC Về việc phòng, chống bão lụt CÔNG ĐIỆN\ntại các tỉnh ven biển\n\
             BAN CHỈ ĐẠO điện:\n- Bộ trưởng các Bộ;\n",
        );
        assert_eq!(head.kind.as_deref(), Some("Công điện"));
        assert_eq!(
            name(&head.issuer),
            Some("Ban Chỉ đạo trồng cây, bảo vệ rừng và quản lý nguồn nước của Chính phủ")
        );
        assert_eq!(head.day, NaiveDate::from_ymd_opt(2025, 9, 5));
        assert_eq!(name(&head.number), Some("53/CĐ-TTg"));
        assert_eq!(
            head.subject.as_deref(),
            Some("Về việc phòng, chống bão lụt tại các tỉnh ven biển")
        );
    }

    #[test]
    fn the_day_beside_what_a_letter_is_about_does_not_cut_it() {
        let head = read_text(
            "SỞ XÂY DỰNG TỈNH SAO MAI     CỘNG HÒA XÃ HỘI CHỦ NGHĨA VIỆT NAM\n\
             Số: 88/SXD-QLN               Độc lập - Tự do - Hạnh phúc\n\
             V/v nghỉ một số dịp          Sao Mai, ngày 02 tháng 10 năm 2025\n\
             Lễ, Tết năm 2026\nKính gửi: Các phòng.\n",
        );
        assert_eq!(head.day, NaiveDate::from_ymd_opt(2025, 10, 2));
        assert_eq!(
            head.subject.as_deref(),
            Some("Nghỉ một số dịp Lễ, Tết năm 2026")
        );
    }

    #[test]
    fn a_place_in_the_list_of_recipients_is_not_the_signer() {
        let text = DECISION.replace("- Sở Tài chính;", " Phú Thọ;");
        assert_eq!(name(&read_text(&text).signer), Some("Nguyễn Văn Bưởi"));
    }

    #[test]
    fn a_family_paper_has_a_kind_but_is_not_official() {
        let head = read_text(
            "CỘNG HÒA XÃ HỘI CHỦ NGHĨA VIỆT NAM\nĐộc lập - Tự do - Hạnh phúc\n\
             GIẤY CHỨNG NHẬN KẾT HÔN\nHọ và tên vợ: Lê Thị Na\nNgày sinh: 02/03/1990\n",
        );
        assert_eq!(head.kind.as_deref(), Some("Giấy chứng nhận kết hôn"));
        assert!(!head.official);
        assert_eq!(name(&head.signer), None);
    }

    #[test]
    fn running_text_says_nothing_of_itself() {
        let head = read_text("Hôm nay trời đẹp. Cả nhà đi chợ mua cam và ổi về ăn.");
        assert_eq!(head, Letterhead::default());
    }
}
