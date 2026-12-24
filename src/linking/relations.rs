//! What a paper says two of its names are to each other, from set phrases and the fields of
//! forms. Each statement keeps the words it was read from.

use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use super::reader::Place;
use super::text::{norm, Text};
use crate::parties::catalogue::PartyKind;

/// Longest quote kept.
const QUOTE: usize = 300;
/// Most statements taken from one paper.
const MAX_STATED: usize = 60;

/// One statement: `subject` has `object` in its field `field`.
#[derive(Debug, Clone, PartialEq)]
pub struct Stated {
    /// The rule that read it; trust is counted by it.
    pub rule: &'static str,
    pub field: &'static str,
    /// Places of the two names, indexes into the places given.
    pub subject: usize,
    pub object: usize,
    /// "Kế toán trưởng".
    pub note: Option<String>,
    pub quote: Range<usize>,
}

/// Every rule's key, for showing how each has done.
pub const RULES: [&str; 21] = [
    "spouse.phrase",
    "spouse.bracket",
    "spouse.certificate",
    "spouse.couple",
    "mother.form",
    "father.form",
    "mother.phrase",
    "father.phrase",
    "household.spouse",
    "household.child",
    "household.parent",
    "child.phrase",
    "sibling.list",
    "position.label",
    "position.signature",
    "position.phrase",
    "legal_rep.label",
    "employment.form",
    "ownership.members",
    "attorney.form",
    "heirs.will",
];

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("valid regex")
}

macro_rules! pattern {
    ($name:ident, $text:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| regex($text));
    };
}

const TITLE: &str = r"(?:pho |p\. ?|tong |quyen |thu truong |cong )*(?:giam doc(?: dieu hanh| kinh doanh| ky thuat| tai chinh)?|chu tich(?: hdqt| hoi dong quan tri| hoi dong thanh vien)?|truong (?:phong|ban|khoa|bo phan|chi nhanh|nhom|van phong)(?: [a-z]+){0,3}|ke toan(?: truong| vien)?|hieu truong|vien truong|chu nhiem|nhan vien(?: [a-z]+){0,2}|ky su(?: [a-z]+){0,2}|thu quy|cong chung vien|giao dich vien|giao vien(?: chu nhiem)?|bao ve|lai xe)";
static TITLE_AFTER: LazyLock<Regex> = LazyLock::new(|| {
    regex(&format!(
        r"^[^\n]{{0,60}}?(?:\n+[^\n]{{0,20}})?(?:chuc vu|chuc danh)\s*:?\s*({TITLE})|^\s*[-,(]\s*({TITLE})"
    ))
});
static TITLE_BEFORE: LazyLock<Regex> =
    LazyLock::new(|| regex(&format!(r"(?:^|[^a-z])({TITLE})\s*:?\s*(?:ong|ba)?\s*$")));
static TITLE_LINE: LazyLock<Regex> = LazyLock::new(|| {
    regex(&format!(
        r"^\W*(?:(?:kt|tm|t/m|tl|tuq)\b\.?[^\n]{{0,40}}?)?({TITLE})(?:\s*(?:duyet|ky ten))?\W*$"
    ))
});
static APPOINTED: LazyLock<Regex> = LazyLock::new(|| {
    regex(&format!(
        r"bo nhiem (?:ong|ba)\s*[^\n]{{0,60}}?(?:giu chuc danh|giu chuc vu|lam)\s+({TITLE})"
    ))
});
pattern!(APPOINT, r"bo nhiem (?:ong|ba)\s*$");
pattern!(
    DISMISS,
    r"(?:mien nhiem|bai nhiem) (?:chuc danh |chuc vu )?([a-z ]{3,60}?) doi voi (?:ong|ba)\s*$"
);
pattern!(
    WORKS_AT,
    r"^[^\n.]{0,60}?(?:lam|la|phu trach)\s([^\n.]{0,50}?)\s*(?:o|tai|cho|cua)\s*$"
);
pattern!(ACTS_FOR, r"dai dien cho\s*:?\s*$");
pattern!(
    LEGAL_REP,
    r"dai dien (?:theo )?phap luat[^\n:]{0,30}:?\s*(?:\n\s*)?(?:\W*(?:ho (?:va )?ten)\s*:\s*)?(?:ong|ba)?\s*$"
);
pattern!(
    PAYSLIP,
    r"ma nv|ma nhan vien|phong ban|bo phan|thuc linh|luong co ban"
);
pattern!(
    SPOUSE_IS,
    r"(?:vo|chong) (?:la ba|la ong|la|toi la)?\s*(?:ba|ong)?\s*:?\s*$"
);
pattern!(MARRIED_TO, r"(?:da )?ket hon voi (?:ong|ba)\s*$");
pattern!(
    BRACKET,
    r"^\s*\(\s*(vo|chong|con)\s*(?:trai|gai|ruot)?\s*\)"
);
pattern!(HUSBAND_FIELD, r"ten (?:nguoi )?chong\s*:?\s*$");
pattern!(WIFE_FIELD, r"ten (?:nguoi )?vo\s*:?\s*$");
pattern!(COUPLE, r"(?:vo chong|ong ba)(?: ong)?\s*:?\s*$");
pattern!(
    WEDDING,
    r"(?:thanh hon|vu quy|tan hon|hon le|le cuoi|dam cuoi)[a-z ]*(?:\bcua\b)?[a-z ]*:?\s*$"
);
pattern!(MOTHER_FIELD, r"(?:ten (?:nguoi )?me|con ba)\s*:?\s*$");
pattern!(
    FATHER_FIELD,
    r"(?:ten (?:nguoi )?(?:cha|bo)|con ong)\s*:?\s*$"
);
pattern!(
    CHILD_FIELD,
    r"(?:chu dem,? ten|chu dem va ten|ho va ten|ho ten|ho va ten hoc sinh|ho ten hoc sinh|ten khai sinh|toi (?:la|ten)|ten toi la)\s*:?\s*$"
);
pattern!(
    OTHER_FIELD,
    r"nguoi|chu ho|cha|me|bo|vo|chong|can bo|yeu cau|di khai"
);
pattern!(HEAD_FIELD, r"ten chu ho\s*:?\s*$|^\W*chu ho\s*:?\s*$");
pattern!(
    TO_HEAD,
    r"quan he voi chu ho\s*:\s*(con dau|con re|vo|chong|con|me|cha|bo)(?:$|[^a-z])"
);
pattern!(
    TO_NAMED,
    r"quan he(?: voi (?:nguoi [a-z ]{2,30}))?\s*:\s*(con dau|con re|vo|chong|con|me|cha|bo)(?:$|[^a-z])"
);
pattern!(HOUSEHOLD_TABLE, r"ho va ten[^\n]*quan he voi chu ho");
pattern!(ROW_RELATION, r"(?:^|[^a-z])(vo|chong|con|me|cha|bo)\s*$");
pattern!(
    MY_PARENT,
    r"(?:la|\() ?(?:la )?(me|cha|bo)(?: ruot| de)?(?: cua)? toi"
);
pattern!(
    CHILD_IS,
    r"(?:^|[^a-z])con (?:trai|gai|la|ruot|toi la|de)(?: la)?\s*(?:ong|ba|anh|chi)?\s*:?\s*$"
);
pattern!(
    CHILD_OF,
    r"^\s*,?\s*(?:la )?con (?:trai |gai |ruot )?(?:cua )?(?:ong|ba|bac|chu|co|anh|chi|cu)\s*$"
);
pattern!(SIBLINGS, r"anh chi em ruot\s*:?|anh, chi, em ruot\s*:?");
pattern!(
    MEMBERS,
    r"thanh vien (?:gop von|sang lap)|co dong (?:sang lap|gop von)|phan von gop|cap cho thanh vien"
);
pattern!(
    PRINCIPAL,
    r"(?:nguoi|ben) uy quyen\s*:?\s*(?:\n\W*)?(?:ho (?:va )?ten\s*:\s*)?(?:ong|ba)?\s*$|toi (?:la|ten la)\s*:?\s*$"
);
pattern!(
    ATTORNEY,
    r"(?:nguoi|ben) (?:duoc|nhan) uy quyen\s*:?\s*(?:\n\W*)?(?:ho (?:va )?ten\s*:\s*)?(?:ong|ba)?\s*$|(?:nay |xin )?uy quyen cho (?:ong|ba|anh|chi)?\s*$"
);
pattern!(
    HEIR,
    r"(?:de lai|thua ke|cho huong)[^\n]{0,60}(?:cho|la)[^\n]{0,30}$"
);
pattern!(
    SIDE,
    r"(?m)^\W*(?:\d\W+)?((?:dai dien )?ben (?:cho |ban|mua|vay|thue|nhan|chuyen)[^\n]{0,60}|ben [ab]\b)[^\n]*"
);
pattern!(
    SIDE_END,
    r"\n\W*(?:dieu \d|hai ben|gia |so tien|noi dung|dai dien ben)"
);

/// The parts of a contract that present side A and side B; empty when it has no two sides.
pub fn sides(text: &Text) -> Vec<Range<usize>> {
    let two_in_one = regex_two_sides();
    let starts: Vec<usize> = SIDE
        .find_iter(&text.plain)
        .filter(|m| !two_in_one.is_match(m.as_str()))
        .map(|m| m.start())
        .take(2)
        .collect();
    let [a, b] = starts[..] else {
        return Vec::new();
    };
    let end = SIDE_END
        .find_at(&text.plain, b)
        .map_or(text.len(), |m| m.start());
    vec![a..b, b..end]
}

/// "BÊN A          BÊN B": the boxes to sign in.
fn regex_two_sides() -> &'static Regex {
    static BOTH: LazyLock<Regex> = LazyLock::new(|| regex(r"ben [a-z ]+\s(?:dai dien )?ben "));
    &BOTH
}

/// Which side a place stands in.
pub fn side_of(sides: &[Range<usize>], at: usize) -> Option<usize> {
    sides.iter().position(|s| s.contains(&at))
}

struct Finder<'t, 'a> {
    text: &'t Text<'a>,
    places: &'t [Place],
    found: Vec<Stated>,
}

impl Finder<'_, '_> {
    fn person(&self, i: usize) -> bool {
        self.places[i].kind == PartyKind::Person
    }

    /// The line before a place and after it.
    fn before(&self, i: usize) -> &str {
        let start = self.places[i].span.start;
        &self.text.plain[self.text.line(start).0..start]
    }

    /// Up to `max` units before a place, over line ends.
    fn before_far(&self, i: usize, max: usize) -> &str {
        let start = self.places[i].span.start;
        &self.text.plain[start.saturating_sub(max)..start]
    }

    fn after(&self, i: usize, max: usize) -> &str {
        let end = self.places[i].span.end;
        &self.text.plain[end..(end + max).min(self.text.len())]
    }

    fn after_on_line(&self, i: usize) -> &str {
        let end = self.places[i].span.end;
        &self.text.plain[end..self.text.line(end).1]
    }

    fn people(&self) -> impl DoubleEndedIterator<Item = usize> + '_ {
        (0..self.places.len()).filter(|i| self.person(*i))
    }

    fn first_person(&self, mut wanted: impl FnMut(usize) -> bool) -> Option<usize> {
        self.people().find(|i| wanted(*i))
    }

    fn person_before(&self, i: usize) -> Option<usize> {
        self.people().filter(|p| *p < i).next_back()
    }

    fn person_after(&self, at: usize) -> Option<usize> {
        self.people().find(|p| self.places[*p].span.start >= at)
    }

    fn state(
        &mut self,
        rule: &'static str,
        field: &'static str,
        subject: usize,
        object: usize,
        note: Option<String>,
    ) {
        let (a, b) = (&self.places[subject], &self.places[object]);
        if a.norm == b.norm && a.kind == b.kind || self.found.len() >= MAX_STATED {
            return;
        }
        let both_ways = field == "rel.spouse" || field == "rel.sibling";
        let same = |s: &Stated| {
            let ends = (
                self.places[s.subject].norm.as_str(),
                self.places[s.object].norm.as_str(),
            );
            let here = (a.norm.as_str(), b.norm.as_str());
            s.field == field && (ends == here || both_ways && (ends.1, ends.0) == here)
        };
        if self.found.iter().any(same) {
            return;
        }
        let near = |p: &Place, q: &Place| p.span.start.abs_diff(q.span.start) <= QUOTE - 60;
        let span = if near(a, b) {
            a.span.start.min(b.span.start)..a.span.end.max(b.span.end)
        } else {
            // Too far apart for one quote: the line that has the label.
            let labelled = if field.starts_with("role.") { b } else { a };
            labelled.span.clone()
        };
        let (start, end) = self.text.quote(span.start, span.end, QUOTE);
        self.found.push(Stated {
            rule,
            field,
            subject,
            object,
            note,
            quote: start..end,
        });
    }

    /// The words of a title as printed.
    fn title(&self, start: usize, end: usize) -> String {
        let printed = self.text.words(start, end);
        let mut chars = printed.to_lowercase().chars().collect::<Vec<_>>();
        if let Some(first) = chars.first_mut() {
            *first = first.to_uppercase().next().unwrap_or(*first);
        }
        chars.into_iter().collect()
    }

    fn spouses(&mut self) {
        let people: Vec<usize> = self.people().collect();
        let husband = self.first_person(|i| HUSBAND_FIELD.is_match(self.before(i)));
        let wife = self.first_person(|i| WIFE_FIELD.is_match(self.before(i)));
        if let (Some(husband), Some(wife)) = (husband, wife) {
            self.state("spouse.certificate", "rel.spouse", husband, wife, None);
        }
        for &i in &people {
            let before = self.before(i);
            let married = MARRIED_TO.is_match(before);
            if (SPOUSE_IS.is_match(before)
                && !WIFE_FIELD.is_match(before)
                && !HUSBAND_FIELD.is_match(before)
                && !COUPLE.is_match(before))
                || married
            {
                // "Bên A nhận tiền qua vợ là bà B": the wife of whoever is side A.
                let sides = sides(self.text);
                let of_side = ["ben a", "ben b"].iter().position(|s| before.contains(s));
                let of_side = of_side.zip(sides.first()).and_then(|(side, _)| {
                    self.first_person(|p| p < i && sides[side].contains(&self.places[p].span.start))
                });
                if let Some(other) = of_side {
                    self.state("spouse.phrase", "rel.spouse", other, i, None);
                } else if let Some(other) = self.person_before(i) {
                    let between = self.places[other].span.end..self.places[i].span.start;
                    let gap = &self.text.plain[between];
                    if gap.len() < 200 || married {
                        self.state("spouse.phrase", "rel.spouse", other, i, None);
                    }
                }
            }
            let bracket = |i: usize| {
                let c = BRACKET.captures(self.after(i, 16))?;
                Some(c[1].to_string())
            };
            if let Some(word) = bracket(i) {
                let own = &self.places[i].norm;
                let other = people.iter().copied().rev().find(|o| {
                    *o < i
                        && self.places[*o].norm != *own
                        && !self.before(*o).contains("dai dien")
                        && bracket(*o).is_none()
                });
                match other {
                    Some(other) if word == "con" => {
                        self.state("child.phrase", "rel.child", other, i, None);
                    }
                    Some(other) => self.state("spouse.bracket", "rel.spouse", other, i, None),
                    None => {}
                }
            }
            if COUPLE.is_match(self.before_far(i, 24)) {
                let next = people.iter().copied().find(|n| *n > i);
                if let Some(next) = next {
                    let between = self.places[i].span.end..self.places[next].span.start;
                    let gap = self.text.plain[between].trim();
                    if matches!(gap, "" | "va" | "voi" | "-" | "," | "&") {
                        self.state("spouse.couple", "rel.spouse", i, next, None);
                    }
                }
            }
            if WEDDING.is_match(self.before_far(i, 60)) {
                let next = people.iter().copied().find(|n| *n > i);
                if let Some(next) = next {
                    let between = self.places[i].span.end..self.places[next].span.start;
                    if matches!(self.text.plain[between].trim(), "va" | "&" | "-" | "cung") {
                        self.state("spouse.couple", "rel.spouse", i, next, None);
                    }
                }
            }
        }
    }

    /// The person a birth certificate, a school record or a declaration is about.
    fn child(&self) -> Option<usize> {
        self.first_person(|i| {
            let before = self.before(i);
            let label = before.rsplit("  ").next().unwrap_or(before);
            CHILD_FIELD.is_match(label) && !OTHER_FIELD.is_match(label)
        })
    }

    fn parents(&mut self) {
        let mut child = self.child();
        let forms = [
            ("mother.form", "rel.mother", &*MOTHER_FIELD),
            ("father.form", "rel.father", &*FATHER_FIELD),
        ];
        for (rule, field, label) in forms {
            let parent = self.first_person(|i| label.is_match(self.before(i)));
            let Some(parent) = parent else { continue };
            // A declaration that starts with the parents is signed by the child.
            child = child.or_else(|| {
                let signed = |i: &usize| {
                    self.places[*i].span.start > self.places[parent].span.start
                        && self.before(*i).trim().is_empty()
                        && self.before_far(*i, 40).contains("nguoi khai")
                };
                self.people().filter(signed).next_back()
            });
            if let Some(child) = child {
                self.state(rule, field, child, parent, None);
            }
        }
        for c in MY_PARENT.captures_iter(&self.text.plain) {
            let (at, mother) = (c.get(0).expect("match").start(), &c[1] == "me");
            let parent = self
                .people()
                .filter(|p| self.places[*p].span.end <= at)
                .next_back();
            let me = self.first_person(|i| PRINCIPAL.is_match(self.before(i)));
            if let (Some(parent), Some(me)) = (parent, me) {
                let (rule, field) = if mother {
                    ("mother.phrase", "rel.mother")
                } else {
                    ("father.phrase", "rel.father")
                };
                self.state(rule, field, me, parent, None);
            }
        }
    }

    fn household(&mut self) {
        let head = self.first_person(|i| HEAD_FIELD.is_match(self.before(i)));
        let tie = |finder: &mut Self, head: usize, word: &str, other: usize| match word {
            "vo" | "chong" => {
                finder.state("household.spouse", "rel.spouse", head, other, None);
            }
            "con" => finder.state("household.child", "rel.child", head, other, None),
            "me" => finder.state("household.parent", "rel.mother", head, other, None),
            "cha" | "bo" => finder.state("household.parent", "rel.father", head, other, None),
            // Children by marriage.
            _ => {}
        };
        let marks: Vec<(usize, usize, String)> = TO_HEAD
            .captures_iter(&self.text.plain)
            .map(|c| {
                let whole = c.get(0).expect("match");
                (whole.start(), whole.end(), c[1].to_string())
            })
            .collect();
        let first_mark = marks.first().map_or(0, |m| m.0);
        for (start, end, word) in marks {
            let Some(head) = head else { break };
            // On some cards the relation stands above each name, on others below it; on a request
            // the person comes first and the head after.
            let head_end = self.places[head].span.end;
            let name_first = |p: usize| {
                let place = &self.places[p];
                (head_end..first_mark).contains(&place.span.start)
                    && place.norm != self.places[head].norm
            };
            let above = head_end < start && !self.people().any(name_first);
            let next = self.person_after(end);
            let near = |i: &usize| self.places[*i].span.start - end < 60;
            let other = match next.filter(near).filter(|n| *n != head && above) {
                Some(next) => Some(next),
                None => self
                    .people()
                    .filter(|p| {
                        self.places[*p].span.end <= start
                            && self.places[*p].norm != self.places[head].norm
                    })
                    .next_back(),
            };
            if let Some(other) = other {
                tie(self, head, &word, other);
            }
        }
        if let (Some(head), Some(table)) = (head, HOUSEHOLD_TABLE.find(&self.text.plain)) {
            let rows: Vec<(usize, String)> = self
                .people()
                .filter(|i| self.places[*i].span.start > table.end())
                .filter_map(|i| {
                    let relation = ROW_RELATION.captures(self.after_on_line(i))?;
                    Some((i, relation[1].to_string()))
                })
                .collect();
            for (person, word) in rows {
                tie(self, head, &word, person);
            }
        }
    }

    fn children(&mut self) {
        let people: Vec<usize> = self.people().collect();
        for &i in &people {
            let before = self.before(i);
            if CHILD_IS.is_match(before)
                && !FATHER_FIELD.is_match(before)
                && !MOTHER_FIELD.is_match(before)
            {
                // Of the person the paper is about, unless this one opens it.
                let parent = people
                    .iter()
                    .copied()
                    .find(|p| *p < i && self.places[*p].norm != self.places[i].norm);
                if let Some(parent) = parent
                    .filter(|_| !before.contains("con gai ong") && !before.contains("con trai ong"))
                {
                    self.state("child.phrase", "rel.child", parent, i, None);
                }
            }
            let next = people.iter().copied().find(|n| *n > i);
            if let Some(next) = next {
                let gap = &self.text.plain[self.places[i].span.end..self.places[next].span.start];
                if CHILD_OF.is_match(gap) {
                    self.state("child.phrase", "rel.child", next, i, None);
                }
            }
        }
        let marks: Vec<(usize, String)> = TO_NAMED
            .captures_iter(&self.text.plain)
            .filter(|c| !c[0].contains("chu ho"))
            .map(|c| (c.get(0).expect("match").start(), c[1].to_string()))
            .collect();
        for (at, word) in marks {
            let earlier: Vec<usize> = people
                .iter()
                .copied()
                .filter(|p| self.places[*p].span.end <= at)
                .collect();
            let [.., first, second] = earlier[..] else {
                continue;
            };
            match word.as_str() {
                "con" => self.state("child.phrase", "rel.child", first, second, None),
                "vo" | "chong" => self.state("spouse.phrase", "rel.spouse", first, second, None),
                _ => {}
            }
        }
        if let Some(m) = SIBLINGS.find(&self.text.plain) {
            let end = m.end();
            let own = self.child().or_else(|| {
                people.iter().copied().rev().find(|i| {
                    self.before(*i).trim().is_empty()
                        && self.before_far(*i, 40).contains("nguoi khai")
                })
            });
            let listed: Vec<usize> = people
                .iter()
                .copied()
                .filter(|i| self.places[*i].span.start > end)
                .take_while(|i| {
                    let before = self.before(*i).trim();
                    !before.is_empty() && before.len() <= 4
                })
                .collect();
            for i in listed {
                if let Some(own) = own {
                    self.state("sibling.list", "rel.sibling", own, i, None);
                }
            }
        }
    }

    /// The organisation whose paper this is: the last one named in its heading.
    fn heading(&self) -> Option<usize> {
        let mut heads = (0..self.places.len()).filter(|i| {
            let place = &self.places[*i];
            place.kind == PartyKind::Organization
                && self.text.plain[..place.span.start]
                    .lines()
                    .filter(|l| !l.trim().is_empty())
                    .count()
                    <= 4
        });
        let first = heads.next()?;
        let office = |i: usize| {
            let name = &self.places[i].norm;
            ["so ", "bo ", "tong cong ty "]
                .iter()
                .any(|p| name.starts_with(p))
        };
        // "SỞ Y TẾ HÀ NỘI" stands above the hospital that issues the paper.
        if office(first) {
            let own_line = |i: &usize| self.before(*i).trim().is_empty();
            return heads.next().filter(own_line).or(Some(first));
        }
        Some(first)
    }

    /// The organisation somebody with a title belongs to.
    fn organization_of(&self, person: usize) -> Option<usize> {
        let span = &self.places[person].span;
        let organizations =
            || (0..self.places.len()).filter(|i| self.places[*i].kind == PartyKind::Organization);
        let line = self.text.line(span.start);
        let after = organizations().find(|o| {
            let start = self.places[*o].span.start;
            start >= span.end
                && start - span.end < 140
                && (ACTS_FOR.is_match(self.before(*o)) || start < line.1 && start - span.end < 50)
        });
        if after.is_some() {
            return after;
        }
        let sides = sides(self.text);
        if let Some(side) = side_of(&sides, span.start) {
            return organizations()
                .filter(|o| sides[side].contains(&self.places[*o].span.start) && *o < person)
                .last();
        }
        self.heading()
    }

    fn offices(&mut self) {
        let people: Vec<usize> = self.people().collect();
        for i in people {
            let before = self.before(i);
            if LEGAL_REP.is_match(self.before_far(i, 90)) {
                let company = self
                    .company_registered()
                    .or_else(|| self.organization_of(i));
                if let Some(company) = company {
                    let note = self.title_after(i);
                    self.state("legal_rep.label", "role.legal_rep", company, i, note);
                }
                continue;
            }
            let nothing = |s: &str| !s.bytes().any(|b| b.is_ascii_alphanumeric());
            let own_line = nothing(before) && nothing(self.after_on_line(i));
            let found = if let Some(title) = self.title_after(i) {
                Some(("position.label", title))
            } else if let Some(c) = TITLE_BEFORE.captures(before) {
                let m = c.get(1).expect("title");
                let line = self.text.line(self.places[i].span.start).0;
                Some((
                    "position.label",
                    self.title(line + m.start(), line + m.end()),
                ))
            } else if APPOINT.is_match(before) {
                let line = self.text.line(self.places[i].span.start);
                APPOINTED
                    .captures(&self.text.plain[line.0..line.1])
                    .map(|c| {
                        let m = c.get(1).expect("title");
                        (
                            "position.phrase",
                            self.title(line.0 + m.start(), line.0 + m.end()),
                        )
                    })
            } else if let Some(c) = DISMISS.captures(before) {
                let m = c.get(1).expect("title");
                let line = self.text.line(self.places[i].span.start).0;
                Some((
                    "position.phrase",
                    self.title(line + m.start(), line + m.end()),
                ))
            } else if own_line {
                self.title_above(i).map(|t| ("position.signature", t))
            } else {
                None
            };
            // "Trưởng phòng đào tạo và ông X": the title is somebody else's.
            pattern!(AND, r"(?:^| )(?:va|cung|voi|cua|gui)$");
            let found = found.filter(|(_, title)| !AND.is_match(&norm(title)));
            let Some((rule, title)) = found else {
                self.work_place(i);
                continue;
            };
            let office = (title == "Công chứng viên").then(|| {
                let notary = |o: &usize| self.places[*o].norm.contains("cong chung");
                (0..self.places.len()).find(notary)
            });
            if let Some(company) = office.unwrap_or_else(|| self.organization_of(i)) {
                self.state(rule, "role.position", company, i, Some(title));
            }
        }
    }

    fn title_after(&self, i: usize) -> Option<String> {
        let next = self
            .places
            .get(i + 1)
            .map_or(self.text.len(), |p| p.span.start);
        let end = self.places[i].span.end;
        let reach = (next - end.min(next)).min(120);
        let c = TITLE_AFTER.captures(self.after(i, reach))?;
        let m = c.get(1).or_else(|| c.get(2))?;
        Some(self.title(end + m.start(), end + m.end()))
    }

    /// The title a signature stands under, when it is the only one on its line.
    fn title_above(&self, i: usize) -> Option<String> {
        let line = self.text.line(self.places[i].span.start).0;
        let mut end = line;
        while end > 0 {
            let start = self.text.line(end - 1).0;
            let above = &self.text.plain[start..end - 1];
            if !above.trim().is_empty() {
                let c = TITLE_LINE.captures(above)?;
                let m = c.get(1)?;
                return Some(self.title(start + m.start(), start + m.end()));
            }
            end = start;
        }
        None
    }

    /// "làm trưởng phòng ở Công ty X", and forms that only employers fill in.
    fn work_place(&mut self, i: usize) {
        let end = self.places[i].span.end;
        let line_end = self.text.line(end).1;
        let next = (i + 1..self.places.len()).find(|o| {
            self.places[*o].kind == PartyKind::Organization && self.places[*o].span.start < line_end
        });
        if let Some(company) = next.filter(|n| *n == i + 1) {
            let between = &self.text.plain[end..self.places[company].span.start];
            if WORKS_AT.is_match(between) {
                self.state("position.phrase", "employment.org", i, company, None);
                return;
            }
        }
        let labelled = CHILD_FIELD.is_match(self.before(i));
        if labelled && PAYSLIP.is_match(self.after(i, 90)) {
            if let Some(company) = self.heading() {
                self.state("employment.form", "employment.org", i, company, None);
            }
        }
    }

    /// "xác nhận ông X … là nhân viên của công ty", "tuyển dụng ông X", the worker of a contract.
    fn employment(&mut self) {
        pattern!(
            HIRED,
            r"(?:tuyen dung|xac nhan|chung nhan) (?:ong|ba|anh|chi)?\s*(?:/ba)?\s*$"
        );
        pattern!(
            STAFF,
            r"tuyen dung|nhan vien|dang (?:lam viec|cong tac)|vao lam viec|thu nhap"
        );
        pattern!(CONTRACT, r"hop dong lao dong");
        pattern!(
            WORKER,
            r"(?:va |ben kia |nguoi lao dong|mot ben la ong/ba|mot ben la ong|mot ben la ba)"
        );
        pattern!(ROW, r"^\s*\d{1,3}[.)]?\s+$");
        pattern!(WAGES, r"(?:bang (?:thanh toan )?luong|bang luong)");
        let company = self.heading();
        let contract = CONTRACT.is_match(&self.text.plain);
        let wages = WAGES.is_match(&self.text.plain);
        if let ([one, other], true) = (&sides(self.text)[..], contract) {
            let first_in = |side: &Range<usize>| {
                (0..self.places.len()).find(|i| side.contains(&self.places[*i].span.start))
            };
            let sides = [first_in(one), first_in(other)];
            let of_kind = |person: bool| {
                let mut sides = sides.iter().flatten().copied();
                sides.find(|i| self.person(*i) == person)
            };
            if let (Some(worker), Some(company)) = (of_kind(true), of_kind(false)) {
                self.state("employment.form", "employment.org", worker, company, None);
            }
        }
        let people: Vec<usize> = self.people().collect();
        for i in people {
            let before = self.before(i);
            let line = self.text.line(self.places[i].span.start);
            let on_line = &self.text.plain[line.0..line.1];
            if HIRED.is_match(before) && STAFF.is_match(on_line) {
                let named = (0..self.places.len()).find(|o| {
                    self.places[*o].kind == PartyKind::Organization
                        && line.0 <= self.places[*o].span.start
                        && self.places[*o].span.start < line.1
                });
                if let Some(company) = named.or(company) {
                    self.state("employment.form", "employment.org", i, company, None);
                }
            } else if contract && WORKER.is_match(before) && before.contains("va mot ben") {
                let employer = (0..i)
                    .rev()
                    .find(|o| self.places[*o].kind == PartyKind::Organization);
                if let Some(company) = employer {
                    self.state("employment.form", "employment.org", i, company, None);
                }
            } else if wages && ROW.is_match(before) {
                let employer = company.or_else(|| {
                    (0..i)
                        .rev()
                        .find(|o| self.places[*o].kind == PartyKind::Organization)
                });
                if let Some(company) = employer {
                    self.state("employment.form", "employment.org", i, company, None);
                }
            }
        }
    }

    fn owners(&mut self) {
        let Some(m) = MEMBERS.find(&self.text.plain) else {
            return;
        };
        let end = m.end();
        let Some(company) = self.heading().or_else(|| {
            (0..self.places.len()).find(|i| {
                self.places[*i].kind == PartyKind::Organization && self.places[*i].span.start < end
            })
        }) else {
            return;
        };
        pattern!(SHARE, r"\d+(?:[.,]\d+)?\s?%|gop|von");
        pattern!(
            LISTED,
            r"^\W*(?:\d{1,3}\W+)?(?:ong|ba)?\s*$|thanh vien\s*:\s*$"
        );
        let company = self.company_registered().unwrap_or(company);
        let owners: Vec<usize> = self
            .people()
            .filter(|i| self.places[*i].span.start > end || self.before(*i).contains("thanh vien"))
            .take_while(|i| LISTED.is_match(self.before(*i)) && SHARE.is_match(self.after(*i, 160)))
            .collect();
        for i in owners {
            self.state("ownership.members", "ownership", i, company, None);
        }
    }

    /// The company a certificate of registration is about, which is not the office that issues it.
    fn company_registered(&self) -> Option<usize> {
        (0..self.places.len()).find(|i| {
            let place = &self.places[*i];
            place.kind == PartyKind::Organization
                && ["cong ty", "cty", "doanh nghiep", "hop tac xa"]
                    .iter()
                    .any(|k| place.norm.starts_with(k))
        })
    }

    fn mandates(&mut self) {
        if !self.text.plain.contains("uy quyen") && !self.text.plain.contains("di chuc") {
            return;
        }
        let attorney = self.first_person(|i| ATTORNEY.is_match(self.before_far(i, 60)));
        let principal = self
            .first_person(|i| Some(i) != attorney && PRINCIPAL.is_match(self.before_far(i, 60)));
        if let (Some(principal), Some(attorney)) = (principal, attorney) {
            self.state(
                "attorney.form",
                "power_of_attorney",
                principal,
                attorney,
                None,
            );
        }
        if self.text.plain.contains("di chuc") {
            let testator = self.first_person(|i| PRINCIPAL.is_match(self.before(i)));
            let heirs: Vec<usize> = self
                .people()
                .filter(|i| HEIR.is_match(self.before(*i)))
                .collect();
            for heir in heirs {
                if let Some(testator) = testator {
                    self.state("heirs.will", "heirs", testator, heir, None);
                }
            }
        }
    }
}

/// Everything the text states about the names at `places`.
pub fn find(text: &Text, places: &[Place]) -> Vec<Stated> {
    let mut finder = Finder {
        text,
        places,
        found: Vec::new(),
    };
    finder.spouses();
    finder.parents();
    finder.household();
    finder.children();
    finder.offices();
    finder.employment();
    finder.owners();
    finder.mandates();
    debug_assert!(finder.found.iter().all(|s| RULES.contains(&s.rule)));
    finder.found
}

/// Whether a note or a quote is really in the text: compared without accents and spacing.
pub fn is_quoted(text: &str, quote: &str) -> bool {
    norm(text).contains(&norm(quote))
}

#[cfg(test)]
mod tests {
    use super::super::directory::Directory;
    use super::super::reader;

    /// "field: subject - object" for everything a text states.
    fn stated(raw: &str) -> Vec<String> {
        let read = reader::read(raw, &Directory::default());
        let name = |place: usize| {
            let norm = &read.places[place].norm;
            read.names
                .iter()
                .find(|n| n.norm == *norm)
                .unwrap()
                .name
                .as_str()
        };
        read.stated
            .iter()
            .map(|s| format!("{}: {} - {}", s.field, name(s.subject), name(s.object)))
            .collect()
    }

    #[test]
    fn a_household_card_names_its_members_above_or_below_what_they_are() {
        let expected = [
            "rel.spouse: Lê Văn An - Trần Thị Bình",
            "rel.child: Lê Văn An - Lê Văn Cường",
        ];
        let below =
            "Họ và tên chủ hộ: LÊ VĂN AN\n1. Họ và tên: TRẦN THỊ BÌNH\nQuan hệ với chủ hộ: Vợ\n\
                     Ngày sinh: 20/10/1952\n2. Họ và tên: LÊ VĂN CƯỜNG\nQuan hệ với chủ hộ: Con";
        let above =
            "Họ và tên chủ hộ: LÊ VĂN AN\nQuan hệ với chủ hộ: Vợ\nHọ và tên: TRẦN THỊ BÌNH\n\
                     Quan hệ với chủ hộ: Con\nHọ và tên: LÊ VĂN CƯỜNG";
        assert_eq!(stated(below), expected);
        assert_eq!(stated(above), expected);
    }

    #[test]
    fn a_labour_contract_names_the_employer_and_the_worker() {
        let contract = "HỢP ĐỒNG LAO ĐỘNG\nBên A: TRƯỜNG THCS SAO MAI\n\
                        Đại diện: Bà Trần Thị Bình Chức vụ: Hiệu trưởng\nBên B: Ông Lê Văn An\n\
                        Điều 1. Công việc";
        assert!(stated(contract)
            .contains(&"employment.org: Lê Văn An - Trường THCS Sao Mai".to_string()));
    }

    #[test]
    fn families_are_read_from_a_letter_an_invitation_and_a_death_certificate() {
        for (text, expected) in [
            (
                "Cháu là Lê Văn An, con bác Lê Văn Dũng ở Kiến An.",
                "rel.child: Lê Văn Dũng - Lê Văn An",
            ),
            (
                "Tới dự lễ thành hôn của\nLê Văn An và Trần Mỹ Lệ\nVào hồi 11 giờ",
                "rel.spouse: Lê Văn An - Trần Mỹ Lệ",
            ),
            (
                "Họ và tên: LÊ VĂN DŨNG\nNgười đi khai tử: Lê Văn An\n\
                 Quan hệ với người chết: con",
                "rel.child: Lê Văn Dũng - Lê Văn An",
            ),
            (
                "Họ và tên người bệnh: TRẦN THỊ BÌNH Tuổi: 70\n\
                 Người nhà: Lê Thị Hoa (con gái), điện thoại 0936 402 118",
                "rel.child: Trần Thị Bình - Lê Thị Hoa",
            ),
        ] {
            assert_eq!(stated(text), [expected], "{text}");
        }
    }
}
