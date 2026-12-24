//! Who is linked with whom in one archive: what is stated about them, and who is often seen
//! together. Built from plain rows, so all of it can be worked out and tested without a database.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::OnceLock;

use chrono::{Datelike, NaiveDate};
use uuid::Uuid;

use super::stats::{npmi, Factorials};
use crate::parties::catalogue::{self, PartyKind};

/// An event with more names is a list, not a meeting.
const MAX_IN_EVENT: usize = 30;
/// What a chance meeting may cost over all pairs that ever met.
const FALSE_ALARMS: f64 = 0.01;
/// Years after which a meeting counts for half as recent.
const HALF_LIFE_YEARS: f64 = 3.0;
/// A record in more than this share of the papers, and in this many, is everywhere.
const EVERYWHERE_SHARE: f64 = 0.02;
const EVERYWHERE_PAPERS: usize = 20;

/// Index of a record in [`Graph::nodes`].
pub type Id = usize;

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub id: Uuid,
    pub kind: PartyKind,
    pub name: String,
    pub tentative: bool,
    pub is_self: bool,
    /// The user wants it on no diagram.
    pub off: bool,
}

/// A paper with who it names.
#[derive(Debug, Clone, Default)]
pub struct Paper {
    pub id: Uuid,
    pub day: Option<NaiveDate>,
    /// When it came into the archive, for papers without a date.
    pub added: NaiveDate,
    /// Its own number ("12/2020/HĐTN").
    pub number: Option<String>,
    pub parties: Vec<Id>,
}

/// Photos taken within hours of each other with who is on them.
#[derive(Debug, Clone, Default)]
pub struct Session {
    pub day: Option<NaiveDate>,
    pub parties: Vec<Id>,
}

/// How sure a stated relation is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Standing {
    /// Read in a paper and not confirmed.
    Proposed,
    /// Entered or confirmed by the user, or read by a rule that proved itself.
    Stated,
}

/// "`from` has `to` in its field `field`."
#[derive(Debug, Clone, PartialEq)]
pub struct Relation {
    pub fact: Option<Uuid>,
    pub from: Id,
    pub to: Id,
    pub field: String,
    pub label: Option<String>,
    pub note: Option<String>,
    pub start: Option<String>,
    pub end: Option<String>,
    pub start_day: Option<NaiveDate>,
    pub end_day: Option<NaiveDate>,
    pub ended: bool,
    pub standing: Standing,
}

impl Relation {
    pub fn other(&self, one: Id) -> Id {
        if self.from == one {
            self.to
        } else {
            self.from
        }
    }

    pub fn holds_on(&self, day: NaiveDate) -> bool {
        self.start_day.is_none_or(|d| d <= day) && self.end_day.map_or(!self.ended, |d| d >= day)
    }

    /// Whether it held at any time of a year.
    pub fn holds_in(&self, year: i32) -> bool {
        self.start_day.is_none_or(|d| d.year() <= year)
            && self.end_day.map_or(!self.ended, |d| d.year() >= year)
    }

    /// Employment, offices and ownership.
    pub fn is_work(&self) -> bool {
        self.of_organizations()
            || self.field.starts_with("role.")
            || matches!(
                self.field.as_str(),
                "employment.org"
                    | "rel.colleague"
                    | "ownership"
                    | "beneficial_owner"
                    | "projects"
                    | "contact_person"
                    | "branch"
                    | "supervising_office"
                    | "funder"
            )
    }

    /// Between members of a family.
    pub fn is_family(&self) -> bool {
        matches!(
            self.field.as_str(),
            "rel.father"
                | "rel.mother"
                | "rel.child"
                | "rel.sibling"
                | "rel.spouse"
                | "rel.partner"
                | "rel.relative"
                | "rel.next_of_kin"
                | "rel.household"
                | "guardian"
        ) && !self.of_organizations()
    }

    /// "Parent" and "child" of an organisation are its offices.
    fn of_organizations(&self) -> bool {
        self.label.as_deref() == Some(ORGANIZATION)
    }
}

/// What a relation says, the same whichever of the two it is recorded with.
fn statement(relation: &Relation) -> (&str, Id, Id) {
    let (from, to) = (relation.from, relation.to);
    match relation.field.as_str() {
        "rel.spouse" | "rel.sibling" | "rel.partner" | "rel.friend" | "rel.colleague" | SIGNED => {
            (&relation.field, from.min(to), from.max(to))
        }
        "rel.father" | "rel.mother" => ("rel.child", to, from),
        "role.position" | "role.head" | "role.authorized" => ("employment.org", to, from),
        field => (field, from, to),
    }
}

/// Each statement once: papers repeat it. The surest is kept, then the one with a period, and
/// "mother" before "parent". Who works for somebody is not also the other side of a contract.
pub fn each_once(mut relations: Vec<Relation>) -> Vec<Relation> {
    relations.sort_by_key(|r| {
        let dated = r.start.is_some() || r.end.is_some();
        let vague = r.field == "rel.child";
        (std::cmp::Reverse((r.standing, dated)), vague, r.fact)
    });
    let pair = |r: &Relation| (r.from.min(r.to), r.from.max(r.to));
    let works = relations.iter().filter(|r| r.field == "employment.org");
    let works: HashSet<(Id, Id)> = works.map(pair).collect();
    relations.retain(|r| r.field != SIGNED || !works.contains(&pair(r)));
    let mut said: HashMap<(String, Id, Id), Vec<Option<String>>> = HashMap::new();
    relations.retain(|r| {
        let (field, a, b) = statement(r);
        let periods = said.entry((field.to_string(), a, b)).or_default();
        // Somebody can hold one office twice.
        let another = r.standing == Standing::Stated && r.start.is_some();
        let new = periods.is_empty() || another && !periods.contains(&r.start);
        if new {
            periods.push(r.start.clone());
        }
        new
    });
    relations
}

/// The two sides of a contract, and the buyer of what somebody sold.
pub const SIGNED: &str = "signed";
pub const SOLD: &str = "sold";

/// Marks relations between organisations, whose fields are named like those of families.
pub const ORGANIZATION: &str = "\u{0}organization";

/// How two records appear together.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Together {
    /// Papers and photo sessions both are in, duplicates counted once.
    pub papers: u32,
    pub sessions: u32,
    /// More for events with few others in them.
    pub strength: f64,
    /// The same with older events counting less.
    pub recent: f64,
    pub last: Option<NaiveDate>,
    /// Too often to be chance.
    pub sure: bool,
    /// How much more often than chance, at most 1.
    pub npmi: f64,
}

#[derive(Debug, Clone)]
struct Event {
    photo: bool,
    day: Option<NaiveDate>,
    age_day: Option<NaiveDate>,
    parties: Vec<Id>,
}

/// One pair of [`Graph::often_together`].
#[derive(Debug, Clone, Copy)]
pub struct Pair {
    pub a: Id,
    pub b: Id,
    pub together: Together,
}

pub struct Graph {
    pub nodes: Vec<Node>,
    pub index: HashMap<Uuid, Id>,
    pub relations: Vec<Relation>,
    relations_of: Vec<Vec<usize>>,
    events: Vec<Event>,
    events_of: Vec<Vec<usize>>,
    /// Papers each record is in, copies included.
    papers_of: Vec<usize>,
    papers: usize,
    /// Events with a name in them, papers and sessions apart.
    counted: [usize; 2],
    in_kind: Vec<[usize; 2]>,
    /// Pairs that ever met, papers and sessions apart.
    pairs: [usize; 2],
    factorials: Factorials,
    /// Worked out when first asked for.
    often: OnceLock<Vec<Pair>>,
    /// The day "recent" and "ended" are counted from.
    pub today: NaiveDate,
}

/// Papers that are one event: copies of one paper, or papers with the same number and day.
fn events_of_papers(papers: Vec<Paper>) -> Vec<Event> {
    let mut by_key: HashMap<(NaiveDate, String), usize> = HashMap::new();
    let mut events: Vec<Event> = Vec::new();
    for paper in papers {
        let mut parties = paper.parties;
        parties.sort_unstable();
        parties.dedup();
        let key = paper.day.and_then(|day| {
            let number = paper.number.map(|n| format!("n{n}"));
            // Two scans of one paper have the day and the names in common.
            let names = (parties.len() >= 2).then(|| format!("p{parties:?}"));
            number.or(names).map(|key| (day, key))
        });
        let known = key.as_ref().and_then(|k| by_key.get(k)).copied();
        if let Some(event) = known {
            let all: BTreeSet<Id> = events[event]
                .parties
                .iter()
                .copied()
                .chain(parties)
                .collect();
            events[event].parties = all.into_iter().collect();
            continue;
        }
        if let Some(key) = key {
            by_key.insert(key, events.len());
        }
        events.push(Event {
            photo: false,
            day: paper.day,
            age_day: paper.day.or(Some(paper.added)),
            parties,
        });
    }
    events
}

impl Graph {
    pub fn new(
        nodes: Vec<Node>,
        papers: Vec<Paper>,
        sessions: Vec<Session>,
        mut relations: Vec<Relation>,
        today: NaiveDate,
    ) -> Self {
        let index = nodes.iter().enumerate().map(|(i, n)| (n.id, i)).collect();
        let mut papers_of = vec![0; nodes.len()];
        for paper in &papers {
            for party in paper.parties.iter().copied().collect::<BTreeSet<_>>() {
                papers_of[party] += 1;
            }
        }
        let paper_count = papers.len();
        let mut events = events_of_papers(papers);
        events.extend(sessions.into_iter().map(|s| {
            let mut parties = s.parties;
            parties.sort_unstable();
            parties.dedup();
            Event {
                photo: true,
                day: s.day,
                age_day: s.day,
                parties,
            }
        }));
        events.retain(|e| !e.parties.is_empty() && e.parties.len() <= MAX_IN_EVENT);

        let mut events_of = vec![Vec::new(); nodes.len()];
        let mut in_kind = vec![[0, 0]; nodes.len()];
        let mut counted = [0, 0];
        for (i, event) in events.iter().enumerate() {
            let sort = usize::from(event.photo);
            counted[sort] += 1;
            for party in &event.parties {
                events_of[*party].push(i);
                in_kind[*party][sort] += 1;
            }
        }
        relations.retain(|r| r.from != r.to);
        for relation in &mut relations {
            let both = [relation.from, relation.to]
                .iter()
                .all(|p| nodes[*p].kind == PartyKind::Organization);
            if both {
                relation.label = Some(ORGANIZATION.into());
            }
        }
        let mut relations_of = vec![Vec::new(); nodes.len()];
        for (i, relation) in relations.iter().enumerate() {
            relations_of[relation.from].push(i);
            relations_of[relation.to].push(i);
        }
        let most = counted[0].max(counted[1]);
        let mut graph = Self {
            nodes,
            index,
            relations,
            relations_of,
            events,
            events_of,
            papers_of,
            papers: paper_count,
            counted,
            in_kind,
            pairs: [0, 0],
            factorials: Factorials::up_to(most),
            often: OnceLock::new(),
            today,
        };
        graph.pairs = graph.count_pairs();
        graph
    }

    fn count_pairs(&self) -> [usize; 2] {
        let mut pairs = [0, 0];
        // The record each other was last met by, for papers and for sessions.
        let mut met = [
            vec![usize::MAX; self.nodes.len()],
            vec![usize::MAX; self.nodes.len()],
        ];
        for party in 0..self.nodes.len() {
            for event in &self.events_of[party] {
                let event = &self.events[*event];
                let sort = usize::from(event.photo);
                for other in event.parties.iter().filter(|o| **o > party) {
                    if met[sort][*other] != party {
                        met[sort][*other] = party;
                        pairs[sort] += 1;
                    }
                }
            }
        }
        pairs
    }

    pub fn relations_of(&self, party: Id) -> impl Iterator<Item = &Relation> {
        self.relations_of[party].iter().map(|i| &self.relations[*i])
    }

    /// Whether somebody is stated to be a mother (`true`) or a father.
    pub fn female_parent(&self, id: Id) -> Option<bool> {
        let named = |i: &usize| {
            let relation = &self.relations[*i];
            match relation.field.as_str() {
                "rel.mother" if relation.to == id => Some(true),
                "rel.father" if relation.to == id => Some(false),
                _ => None,
            }
        };
        self.relations_of[id].iter().find_map(named)
    }

    /// How many papers name a record.
    pub fn papers_of(&self, party: Id) -> usize {
        self.papers_of[party]
    }

    /// Whether a record is in so many papers that being in one with it means nothing: the power
    /// company, the bank, the ward office.
    pub fn is_everywhere(&self, party: Id) -> bool {
        let papers = self.papers_of[party];
        papers >= EVERYWHERE_PAPERS && papers as f64 > self.papers as f64 * EVERYWHERE_SHARE
    }

    /// Everyone one record appears with.
    pub fn together_with(&self, party: Id) -> HashMap<Id, Together> {
        let mut met: HashMap<Id, Together> = HashMap::new();
        for event in &self.events_of[party] {
            let event = &self.events[*event];
            for other in event.parties.iter().filter(|o| **o != party) {
                self.meet(met.entry(*other).or_default(), event);
            }
        }
        for (other, together) in &mut met {
            self.judge(party, *other, together);
        }
        met
    }

    /// What two records have in common, nothing when they never met.
    pub fn between(&self, a: Id, b: Id) -> Together {
        self.together_with(a).remove(&b).unwrap_or_default()
    }

    /// The same as [`Self::together_with`] for the events of one year, when only `sure` looks at
    /// all of them.
    pub fn together_in(&self, party: Id, year: i32) -> HashMap<Id, Together> {
        let mut met: HashMap<Id, Together> = HashMap::new();
        for event in &self.events_of[party] {
            let event = &self.events[*event];
            if event.day.is_none_or(|d| d.year() != year) {
                continue;
            }
            for other in event.parties.iter().filter(|o| **o != party) {
                self.meet(met.entry(*other).or_default(), event);
            }
        }
        let all = self.together_with(party);
        for (other, together) in &mut met {
            together.sure = all[other].sure;
            together.npmi = all[other].npmi;
        }
        met
    }

    /// How many papers, copies counted once, name one of these.
    pub fn papers_about(&self, parties: &[Id]) -> usize {
        let events: BTreeSet<usize> = parties
            .iter()
            .flat_map(|p| self.events_of[*p].iter().copied())
            .collect();
        events.iter().filter(|e| !self.events[**e].photo).count()
    }

    /// Adds one event to what is known of a pair in it.
    fn meet(&self, together: &mut Together, event: &Event) {
        let weight = 1.0 / (event.parties.len() - 1) as f64;
        if event.photo {
            together.sessions += 1;
        } else {
            together.papers += 1;
        }
        together.strength += weight;
        let years = event
            .age_day
            .map_or(0.0, |d| (self.today - d).num_days().max(0) as f64 / 365.25);
        together.recent += weight * (-years / HALF_LIFE_YEARS).exp2();
        together.last = together.last.max(event.day);
    }

    /// Whether a pair meets too often for chance, in papers or in photos.
    fn judge(&self, a: Id, b: Id, together: &mut Together) {
        let shared = [together.papers as usize, together.sessions as usize];
        together.npmi = -1.0;
        for sort in 0..2 {
            let (n, ka, kb) = (
                self.counted[sort],
                self.in_kind[a][sort],
                self.in_kind[b][sort],
            );
            if shared[sort] == 0 {
                continue;
            }
            together.npmi = together.npmi.max(npmi(n, ka, kb, shared[sort]));
            if shared[sort] >= 2 {
                let chance = self.factorials.chance(n, ka, kb, shared[sort]);
                together.sure |= chance < FALSE_ALARMS / self.pairs[sort].max(1) as f64;
            }
        }
    }

    /// Every pair that meets too often for chance.
    pub fn often_together(&self) -> &[Pair] {
        self.often.get_or_init(|| self.find_often_together())
    }

    fn find_often_together(&self) -> Vec<Pair> {
        let mut pairs = Vec::new();
        let mut met = vec![Together::default(); self.nodes.len()];
        let mut touched: Vec<Id> = Vec::new();
        for a in 0..self.nodes.len() {
            for event in &self.events_of[a] {
                let event = &self.events[*event];
                for b in event.parties.iter().copied().filter(|b| *b > a) {
                    if met[b].papers + met[b].sessions == 0 {
                        touched.push(b);
                    }
                    self.meet(&mut met[b], event);
                }
            }
            touched.sort_unstable();
            for b in touched.drain(..) {
                let mut together = std::mem::take(&mut met[b]);
                if together.papers.max(together.sessions) >= 2 {
                    self.judge(a, b, &mut together);
                    if together.sure {
                        pairs.push(Pair { a, b, together });
                    }
                }
            }
        }
        pairs
    }

    /// Pairs among a few records that appear together at all.
    pub fn among(&self, parties: &[Id]) -> Vec<Pair> {
        let mut pairs = Vec::new();
        for (i, a) in parties.iter().enumerate() {
            let met = self.together_with(*a);
            for b in &parties[i + 1..] {
                if let Some(together) = met.get(b) {
                    let (a, b) = (*a.min(b), *a.max(b));
                    pairs.push(Pair {
                        a,
                        b,
                        together: *together,
                    });
                }
            }
        }
        pairs
    }

    /// Whether a relation's field is one whose other end is kept secret.
    pub fn is_secret(&self, relation: &Relation) -> bool {
        catalogue::field(self.nodes[relation.from].kind, &relation.field).is_some_and(|f| f.secret)
    }
}

/// A small archive for tests: records are numbered from 0, papers hold lists of them.
#[cfg(test)]
pub mod sample {
    use super::*;

    pub fn day(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    pub fn people(count: usize) -> Vec<Node> {
        (0..count)
            .map(|i| Node {
                id: Uuid::from_u128(i as u128 + 1),
                kind: PartyKind::Person,
                name: format!("P{i}"),
                tentative: false,
                is_self: false,
                off: false,
            })
            .collect()
    }

    pub fn paper(i: usize, parties: &[Id]) -> Paper {
        Paper {
            id: Uuid::from_u128(1000 + i as u128),
            day: None,
            added: day(2026, 1, 1),
            number: None,
            parties: parties.to_vec(),
        }
    }

    pub fn relation(from: Id, field: &str, to: Id) -> Relation {
        Relation {
            fact: None,
            from,
            to,
            field: field.into(),
            label: None,
            note: None,
            start: None,
            end: None,
            start_day: None,
            end_day: None,
            ended: false,
            standing: Standing::Stated,
        }
    }

    pub fn graph(nodes: Vec<Node>, papers: Vec<Paper>, relations: Vec<Relation>) -> Graph {
        Graph::new(nodes, papers, Vec::new(), relations, day(2026, 1, 1))
    }
}

#[cfg(test)]
mod tests {
    use super::sample::*;
    use super::*;

    /// Two who share 4 of 200 papers, each paper of the others having two names of its own.
    fn archive() -> Vec<Paper> {
        let mut papers: Vec<Paper> = (0..4).map(|i| paper(i, &[0, 1])).collect();
        papers.extend((0..98).map(|i| paper(10 + i, &[2 + 2 * i, 3 + 2 * i])));
        papers
    }

    #[test]
    fn those_who_meet_often_are_linked_and_those_who_met_once_are_not() {
        let graph = graph(people(198), archive(), Vec::new());
        let pairs = graph.often_together();
        assert_eq!(pairs.len(), 1);
        assert_eq!((pairs[0].a, pairs[0].b), (0, 1));
        let together = graph.together_with(0)[&1];
        assert_eq!((together.papers, together.sure), (4, true));
        assert_eq!(together, pairs[0].together);
        assert!((together.strength - 4.0).abs() < 1e-9);
        assert!(!graph.together_with(2)[&3].sure);
    }

    #[test]
    fn copies_and_papers_with_one_number_are_one_event() {
        let on = |i, number: Option<&str>, d, parties: &[Id]| Paper {
            day: Some(day(2020, 5, d)),
            number: number.map(String::from),
            ..paper(i, parties)
        };
        let papers = vec![
            on(1, None, 1, &[0, 1]),
            on(2, None, 1, &[1, 0]),
            on(3, Some("12/HD"), 2, &[0, 1]),
            on(4, Some("12/HD"), 2, &[0, 1, 2]),
            on(5, None, 3, &[0, 1]),
        ];
        let graph = graph(people(3), papers, Vec::new());
        assert_eq!(graph.together_with(0)[&1].papers, 3);
        assert_eq!(graph.papers_of(0), 5);
        assert_eq!(graph.together_with(0)[&1].last, Some(day(2020, 5, 3)));
    }

    #[test]
    fn long_lists_say_nothing_about_who_is_on_them() {
        let everyone: Vec<Id> = (0..31).collect();
        let papers = vec![
            paper(1, &everyone),
            paper(2, &everyone),
            paper(3, &[0, 1, 2]),
        ];
        let graph = graph(people(31), papers, Vec::new());
        let met = graph.together_with(0);
        assert_eq!(met.len(), 2);
        assert!((met[&1].strength - 0.5).abs() < 1e-9);
    }

    #[test]
    fn photos_count_by_session_and_older_ones_weigh_less() {
        let session = |y| Session {
            day: Some(day(y, 1, 1)),
            parties: vec![0, 1],
        };
        let graph = Graph::new(
            people(2),
            vec![paper(1, &[0, 1])],
            vec![session(2023), session(2020)],
            Vec::new(),
            day(2026, 1, 1),
        );
        let together = graph.together_with(0)[&1];
        assert_eq!((together.papers, together.sessions), (1, 2));
        assert!((together.recent - (1.0 + 0.5 + 0.25)).abs() < 0.001);
    }

    #[test]
    fn who_is_in_every_paper_is_everywhere() {
        let mut papers = archive();
        for paper in papers.iter_mut().take(30) {
            paper.parties.push(197);
        }
        let graph = graph(people(198), papers, Vec::new());
        assert!(graph.is_everywhere(197) && !graph.is_everywhere(0));
        assert!(!graph.together_with(197)[&0].sure);
    }

    #[test]
    fn what_several_papers_say_is_said_once() {
        let proposed = |r: Relation| Relation {
            standing: Standing::Proposed,
            ..r
        };
        let from = |year: &str, r: Relation| Relation {
            start: Some(year.into()),
            ..r
        };
        let once = each_once(vec![
            proposed(relation(1, "rel.child", 0)),
            relation(0, "rel.mother", 1),
            proposed(relation(2, "role.position", 0)),
            proposed(relation(0, "employment.org", 2)),
            proposed(relation(0, "rel.spouse", 3)),
            proposed(relation(3, "rel.spouse", 0)),
            from("2010", relation(0, "employment.org", 4)),
            from("2015", relation(0, "employment.org", 4)),
            relation(0, "employment.org", 4),
            proposed(relation(6, "rel.child", 5)),
            proposed(relation(5, "rel.father", 6)),
            relation(2, SIGNED, 0),
        ]);
        let said: Vec<(Id, &str, Id)> = once
            .iter()
            .map(|r| (r.from, r.field.as_str(), r.to))
            .collect();
        assert_eq!(said.len(), 6, "{said:?}");
        assert!(said.contains(&(5, "rel.father", 6)));
        assert!(said.contains(&(0, "rel.mother", 1)));
        assert_eq!(said.iter().filter(|s| s.2 == 4).count(), 2);
    }

    #[test]
    fn relations_have_a_time() {
        let mut worked = relation(0, "employment.org", 1);
        worked.start_day = Some(day(2015, 1, 1));
        worked.end_day = Some(day(2019, 12, 31));
        worked.ended = true;
        let held: Vec<i32> = (2013..2022).filter(|y| worked.holds_in(*y)).collect();
        assert_eq!(held, [2015, 2016, 2017, 2018, 2019]);
        worked.end_day = None;
        assert!(!worked.holds_in(2017));
    }
}
