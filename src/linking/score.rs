//! How likely a name in a paper is a record's, after Fellegi and Sunter (1969): every agreement
//! adds log2(m/u) bits, `m` being how often it is seen when the two are one person and `u` how
//! often by chance. The sum starts at the odds of picking the record blindly.

use std::collections::HashMap;

use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use utoipa::ToSchema;
use uuid::Uuid;

/// From here on the link is made without asking: 99 %.
pub const LINK: f64 = 6.6;
/// How far ahead of the next record it must be: ten times as likely.
pub const AHEAD: f64 = 3.3;
/// People there are beyond those with a record; a small archive is not a small world.
const SMALLEST_WORLD: f64 = 1000.0;
/// How many decisions the starting value of `m` counts for.
const PRIOR: f64 = 20.0;
/// Most one shared acquaintance adds, and all of them together.
const ACQUAINTANCE_MAX: f64 = 5.0;
const ACQUAINTANCES_MAX: f64 = 8.0;
/// Someone in more than this share of the papers says nothing about anybody.
const EVERYWHERE: f64 = 0.1;

/// What was compared.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS, ToSchema,
)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Clue {
    /// The name with its accents.
    Name,
    /// The name without accents, as one of the two is written.
    PlainName,
    /// The name but for one letter.
    NearName,
    BirthDate,
    BirthYear,
    Phone,
    Email,
    Ward,
    Gender,
    /// Somebody both appear with.
    Acquaintance,
}

impl Clue {
    pub fn about_the_name(self) -> bool {
        matches!(self, Self::Name | Self::PlainName | Self::NearName)
    }

    /// `m` before anything was confirmed, and `u` where it is the same for everybody.
    fn start(self) -> (f64, f64) {
        match self {
            Self::Name => (0.75, 0.0),
            Self::PlainName => (0.15, 0.0),
            Self::NearName => (0.04, 0.0),
            Self::BirthDate => (0.9, 1.0 / 22_000.0),
            Self::BirthYear => (0.95, 1.0 / 58.0),
            Self::Phone | Self::Email => (0.3, 0.001),
            Self::Ward => (0.6, 0.01),
            Self::Gender => (0.985, 0.5),
            Self::Acquaintance => (0.5, 0.0),
        }
    }
}

/// How often each clue agreed among the links the user confirmed: `(agreed, compared)`.
#[derive(Debug, Clone, Default)]
pub struct Learned(pub HashMap<Clue, (f64, f64)>);

impl Learned {
    pub fn m(&self, clue: Clue) -> f64 {
        let (agreed, compared) = self.0.get(&clue).copied().unwrap_or_default();
        ((PRIOR * clue.start().0 + agreed) / (PRIOR + compared)).clamp(0.01, 0.99)
    }
}

/// One thing that spoke for or against a record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, ToSchema)]
#[ts(export)]
pub struct Reason {
    pub clue: Clue,
    pub agrees: bool,
    pub bits: f32,
    /// The acquaintance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub party_id: Option<Uuid>,
}

/// What a paper says about a name, or what is recorded of a person.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Traits {
    pub birth: Option<NaiveDate>,
    pub birth_year: Option<i32>,
    pub phones: Vec<String>,
    pub emails: Vec<String>,
    pub wards: Vec<String>,
    pub female: Option<bool>,
}

impl Traits {
    fn year(&self) -> Option<i32> {
        self.birth.map(|d| d.year()).or(self.birth_year)
    }
}

#[derive(Debug, Clone)]
pub struct Candidate {
    pub party: Uuid,
    /// How the names compare.
    pub name: Clue,
    pub traits: Traits,
    /// Records in the same paper the candidate is known to have to do with, and the share of all
    /// papers each is in.
    pub acquaintances: Vec<(Uuid, f64)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Weighed {
    pub party: Uuid,
    pub bits: f64,
    pub reasons: Vec<Reason>,
}

impl Weighed {
    pub fn probability(&self) -> f64 {
        1.0 / (1.0 + (-self.bits).exp2())
    }

    /// Whether anything but the name speaks for it.
    fn beyond_the_name(&self) -> bool {
        self.reasons
            .iter()
            .any(|r| r.agrees && r.bits > 0.0 && !r.clue.about_the_name())
    }

    /// Whether what is printed speaks against it.
    pub fn contradicted(&self) -> bool {
        self.reasons
            .iter()
            .any(|r| !r.agrees && matches!(r.clue, Clue::BirthYear | Clue::Gender))
    }
}

/// Weighs one record for a name that `frequency` of all people have, among `population`.
pub fn weigh(
    printed: &Traits,
    candidate: &Candidate,
    frequency: f64,
    population: usize,
    learned: &Learned,
) -> Weighed {
    let mut reasons = Vec::new();
    let mut add = |clue: Clue, agrees: bool, bits: f64, party_id: Option<Uuid>| {
        let bits = bits as f32;
        reasons.push(Reason {
            clue,
            agrees,
            bits,
            party_id,
        });
    };
    let own = &candidate.traits;

    let chance = match candidate.name {
        // Any of about five letters could have been misread.
        Clue::NearName => 5.0 * frequency,
        _ => frequency,
    };
    let name = (learned.m(candidate.name) / chance.min(1.0)).log2();
    add(candidate.name, true, name, None);

    let agreement = |clue: Clue| (learned.m(clue) / clue.start().1).log2();
    let conflict = |clue: Clue| ((1.0 - learned.m(clue)) / (1.0 - clue.start().1)).log2();
    match (printed.birth, own.birth, printed.year(), own.year()) {
        (Some(a), Some(b), ..) if a == b => {
            add(Clue::BirthDate, true, agreement(Clue::BirthDate), None);
        }
        (_, _, Some(a), Some(b)) if a != b => {
            add(Clue::BirthYear, false, conflict(Clue::BirthYear), None);
        }
        // The same year but another day: a slip, or a namesake of the same age.
        (Some(_), Some(_), ..) => add(Clue::BirthDate, false, 0.0, None),
        (_, _, Some(_), Some(_)) => {
            add(Clue::BirthYear, true, agreement(Clue::BirthYear), None);
        }
        _ => {}
    }
    let shared = |a: &[String], b: &[String]| a.iter().any(|x| b.contains(x));
    if shared(&printed.phones, &own.phones) {
        add(Clue::Phone, true, agreement(Clue::Phone), None);
    }
    if shared(&printed.emails, &own.emails) {
        add(Clue::Email, true, agreement(Clue::Email), None);
    }
    if !printed.wards.is_empty() && !own.wards.is_empty() {
        if shared(&printed.wards, &own.wards) {
            add(Clue::Ward, true, agreement(Clue::Ward), None);
        } else {
            add(Clue::Ward, false, conflict(Clue::Ward), None);
        }
    }
    if let (Some(a), Some(b)) = (printed.female, own.female) {
        if a != b {
            add(Clue::Gender, false, conflict(Clue::Gender), None);
        }
    }
    let mut left = ACQUAINTANCES_MAX;
    for (party, share) in &candidate.acquaintances {
        if *share > EVERYWHERE || left <= 0.0 {
            continue;
        }
        let bits = (learned.m(Clue::Acquaintance) / share.max(1e-6)).log2();
        let bits = bits.clamp(0.0, ACQUAINTANCE_MAX).min(left);
        left -= bits;
        add(Clue::Acquaintance, true, bits, Some(*party));
    }

    let start = -(population as f64).max(SMALLEST_WORLD).log2();
    let bits = start + reasons.iter().map(|r| f64::from(r.bits)).sum::<f64>();
    Weighed {
        party: candidate.party,
        bits,
        reasons,
    }
}

/// The record to link without asking, if one is far enough ahead and more than the name says so.
/// Sorts the records, the likeliest first.
pub fn decide(weighed: &mut [Weighed]) -> Option<&Weighed> {
    weighed.sort_by(|a, b| b.bits.total_cmp(&a.bits).then(a.party.cmp(&b.party)));
    let best = weighed.first()?;
    let second = weighed.get(1).map_or(f64::NEG_INFINITY, |w| w.bits);
    let sure = best.bits >= LINK && best.bits - second >= AHEAD;
    (sure && best.beyond_the_name() && !best.contradicted()).then_some(best)
}

/// Family names in the country, in thousandths.
const FAMILIES: [(&str, f64); 18] = [
    ("nguyen", 314.0),
    ("tran", 109.0),
    ("le", 95.0),
    ("pham", 71.0),
    ("hoang", 40.0),
    ("huynh", 25.0),
    ("phan", 45.0),
    ("vu", 25.0),
    ("vo", 25.0),
    ("dang", 21.0),
    ("bui", 20.0),
    ("do", 14.0),
    ("ho", 13.0),
    ("ngo", 13.0),
    ("duong", 10.0),
    ("ly", 5.0),
    ("dinh", 10.0),
    ("truong", 10.0),
];
/// Share of people with the commonest middle names, and with any other or any one given name.
const MIDDLES: [(&str, f64); 2] = [("thi", 0.3), ("van", 0.2)];
const OTHER_MIDDLE: f64 = 0.02;
const GIVEN: f64 = 0.01;
/// How many people of the archive the figures above count for.
const COUNTRY_WEIGHT: f64 = 200.0;

/// How common names are, from the names in the archive.
#[derive(Debug, Clone, Default)]
pub struct Frequencies {
    people: f64,
    names: HashMap<String, f64>,
    family: HashMap<String, f64>,
    middle: HashMap<String, f64>,
    given: HashMap<String, f64>,
}

fn parts(norm: &str) -> Option<(&str, String, &str)> {
    let words: Vec<&str> = norm.split_whitespace().collect();
    match words[..] {
        [family, ref middle @ .., given] => Some((family, middle.join(" "), given)),
        _ => None,
    }
}

impl Frequencies {
    /// From the plain names of every person of the archive, one for each person.
    pub fn new<'n>(norms: impl IntoIterator<Item = &'n str>) -> Self {
        let mut f = Self::default();
        for norm in norms {
            f.people += 1.0;
            *f.names.entry(norm.to_string()).or_default() += 1.0;
            if let Some((family, middle, given)) = parts(norm) {
                *f.family.entry(family.into()).or_default() += 1.0;
                *f.middle.entry(middle).or_default() += 1.0;
                *f.given.entry(given.into()).or_default() += 1.0;
            }
        }
        f
    }

    pub fn people(&self) -> usize {
        self.people as usize
    }

    /// The chance that somebody picked blindly has this name: as often as it occurs, or as its
    /// parts do, whichever is more.
    pub fn of(&self, norm: &str) -> f64 {
        // A small archive says little: names are then as common as in the country.
        let share = |counts: &HashMap<String, f64>, word: &str, country: f64| {
            let here = counts.get(word).copied().unwrap_or_default();
            (here + COUNTRY_WEIGHT * country) / (self.people + COUNTRY_WEIGHT)
        };
        let common = |table: &[(&str, f64)], word: &str, otherwise: f64| {
            let known = table.iter().find(|(name, _)| *name == word);
            known.map_or(otherwise, |(_, share)| *share)
        };
        let seen = self.names.get(norm).copied().unwrap_or_default();
        let Some((family, middle, given)) = parts(norm) else {
            return seen.max(1.0) / (self.people + COUNTRY_WEIGHT);
        };
        let product = share(
            &self.family,
            family,
            common(&FAMILIES, family, 1.0) / 1000.0,
        ) * share(
            &self.middle,
            &middle,
            common(&MIDDLES, &middle, OTHER_MIDDLE),
        ) * share(&self.given, given, GIVEN);
        // Three of the same name among ten people here are chance; among thousands they are not.
        let here = if seen > 1.0 { seen } else { 0.0 };
        product.max((here + COUNTRY_WEIGHT * product) / (self.people + COUNTRY_WEIGHT))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, by: f64) {
        assert!((a - b).abs() < by, "{a} is not {b}");
    }

    fn candidate(party: u128, traits: Traits) -> Candidate {
        Candidate {
            party: Uuid::from_u128(party),
            name: Clue::Name,
            traits,
            acquaintances: Vec::new(),
        }
    }

    fn born(year: i32) -> Traits {
        Traits {
            birth_year: Some(year),
            ..Default::default()
        }
    }

    /// "Nguyễn Văn Hùng" among 5,000 people, held by one in 1,360 (0.38 · 0.25 · …).
    #[test]
    fn the_worked_example_comes_out_as_by_hand() {
        let frequency = 0.75 / 2f64.powf(10.0);
        let learned = Learned::default();
        let weigh = |printed: &Traits, c: &Candidate| weigh(printed, c, frequency, 5000, &learned);

        let name_only = weigh(&Traits::default(), &candidate(1, born(1980)));
        close(name_only.bits, 10.0 - 12.288, 0.01);
        close(name_only.probability(), 0.17, 0.01);

        let with_year = weigh(&born(1980), &candidate(1, born(1980)));
        close(with_year.bits - name_only.bits, 5.8, 0.05);
        close(with_year.probability(), 0.92, 0.01);

        let mut acquainted = candidate(1, born(1980));
        acquainted.acquaintances = vec![(Uuid::from_u128(9), 0.001)];
        let with_friend = weigh(&born(1980), &acquainted);
        close(with_friend.probability(), 0.997, 0.001);

        assert!(decide(&mut [with_year]).is_none());
        assert!(decide(&mut [with_friend.clone()]).is_some());
        // A second record nearly as likely: ask.
        let rival = Weighed {
            party: Uuid::from_u128(2),
            bits: with_friend.bits - 3.0,
            ..with_friend.clone()
        };
        assert!(decide(&mut [rival, with_friend]).is_none());
    }

    #[test]
    fn each_clue_weighs_what_the_table_says() {
        let printed = Traits {
            birth: NaiveDate::from_ymd_opt(1980, 5, 6),
            phones: vec!["0912345678".into()],
            wards: vec!["an khe".into()],
            female: Some(true),
            ..Default::default()
        };
        let other = Traits {
            birth: NaiveDate::from_ymd_opt(1981, 5, 6),
            phones: vec!["0912345678".into()],
            wards: vec!["phu cat".into()],
            female: Some(false),
            ..Default::default()
        };
        let bits = |a: &Traits, b: &Traits| -> Vec<(Clue, f32)> {
            let weighed = weigh(
                a,
                &candidate(1, b.clone()),
                0.001,
                5000,
                &Learned::default(),
            );
            let reasons = weighed.reasons.iter().skip(1);
            reasons
                .map(|r| (r.clue, (r.bits * 10.0).round() / 10.0))
                .collect()
        };
        assert_eq!(
            bits(&printed, &other),
            [
                (Clue::BirthYear, -4.3),
                (Clue::Phone, 8.2),
                (Clue::Ward, -1.3),
                (Clue::Gender, -5.1)
            ]
        );
        assert_eq!(
            bits(&printed, &printed),
            [
                (Clue::BirthDate, 14.3),
                (Clue::Phone, 8.2),
                (Clue::Ward, 5.9)
            ]
        );
    }

    #[test]
    fn a_name_alone_never_links_however_rare() {
        let rare = weigh(
            &Traits::default(),
            &candidate(1, Traits::default()),
            1e-9,
            1000,
            &Learned::default(),
        );
        assert!(rare.bits > 15.0);
        assert!(decide(&mut [rare]).is_none());
    }

    #[test]
    fn acquaintances_add_up_to_a_limit_and_those_everywhere_nothing() {
        let mut c = candidate(1, Traits::default());
        c.acquaintances = vec![
            (Uuid::from_u128(5), 0.5),
            (Uuid::from_u128(6), 0.0001),
            (Uuid::from_u128(7), 0.0001),
            (Uuid::from_u128(8), 0.0001),
        ];
        let weighed = weigh(&Traits::default(), &c, 0.001, 1000, &Learned::default());
        let from_friends: Vec<f32> = weighed.reasons[1..].iter().map(|r| r.bits).collect();
        assert_eq!(from_friends, [5.0, 3.0]);
    }

    #[test]
    fn confirmations_move_m_slowly() {
        let mut learned = Learned::default();
        close(learned.m(Clue::Phone), 0.3, 1e-9);
        learned.0.insert(Clue::Phone, (30.0, 30.0));
        close(learned.m(Clue::Phone), (20.0 * 0.3 + 30.0) / 50.0, 1e-9);
    }

    #[test]
    fn common_names_are_common_and_unseen_ones_are_rare() {
        let names = [
            "nguyen van hung",
            "nguyen van hung",
            "nguyen thi lan",
            "tran van an",
        ];
        let f = Frequencies::new(names);
        assert_eq!(f.people(), 4);
        // family (3 + 62.8) / 204, middle "van" (3 + 40) / 204, given "an" (1 + 2) / 204
        let parts = 65.8 / 204.0 * (43.0 / 204.0);
        close(f.of("nguyen van an"), parts * 3.0 / 204.0, 1e-9);
        // "hung" (2 + 2) / 204, and two of the whole name.
        let whole = parts * 4.0 / 204.0;
        close(f.of("nguyen van hung"), (2.0 + 200.0 * whole) / 204.0, 1e-9);
        assert!(f.of("ton that quang") < 0.0002);
        // Where thousands are known, only they count.
        let many =
            Frequencies::new((0..5000).map(|i| if i % 5 == 0 { names[0] } else { names[2] }));
        close(many.of("nguyen van hung"), 0.2, 0.01);
    }
}
