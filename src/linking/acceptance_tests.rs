//! How well names and relations are read from an invented library of 160 papers, each as typed,
//! without accents, from a scan and from a photograph of a print. The rules were tuned on the
//! half marked "tuned"; the other half was written before them and only measures.
//! `cargo test linking::acceptance -- --nocapture` prints the figures.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::Deserialize;
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

use super::directory::{Directory, KnownName};
use super::reader::read;
use super::relations::is_quoted;
use super::stats::{trust, Trust};
use super::text::norm;
use crate::parties::catalogue::PartyKind;

#[derive(Deserialize)]
struct Library {
    people: Vec<Party>,
    orgs: Vec<Party>,
    documents: Vec<Paper>,
}

#[derive(Deserialize)]
struct Party {
    id: String,
    name: String,
}

#[derive(Deserialize)]
struct Paper {
    id: String,
    half: String,
    clean: String,
    scan: String,
    photo: String,
    people: Vec<String>,
    orgs: Vec<String>,
    relations: Vec<(String, String, String)>,
}

fn library() -> Library {
    serde_json::from_str(include_str!("../../tests/data/linking/library.json")).unwrap()
}

/// The text as somebody types it who leaves the accents out.
fn without_accents(text: &str) -> String {
    text.nfd()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
        .map(|c| match c {
            'đ' => 'd',
            'Đ' => 'D',
            c => c,
        })
        .collect()
}

#[derive(Default, Clone, Copy)]
struct Tally {
    right: usize,
    wrong: usize,
    missed: usize,
}

impl Tally {
    fn add<T: Ord>(&mut self, expected: &BTreeSet<T>, found: &BTreeSet<T>) {
        self.right += expected.intersection(found).count();
        self.wrong += found.difference(expected).count();
        self.missed += expected.difference(found).count();
    }

    fn precision(self) -> f64 {
        self.right as f64 / (self.right + self.wrong).max(1) as f64
    }

    fn recall(self) -> f64 {
        self.right as f64 / (self.right + self.missed).max(1) as f64
    }
}

type Relation = (String, String, String);

/// Which way round a relation is told does not matter, nor by which field.
fn told(field: &str, subject: &str, object: &str) -> Relation {
    let (a, b) = (subject.to_string(), object.to_string());
    let sorted = |kind: &str, a: String, b: String| {
        if a < b {
            (a, kind.to_string(), b)
        } else {
            (b, kind.to_string(), a)
        }
    };
    match field {
        "rel.spouse" | "spouse" => sorted("spouse", a, b),
        "rel.sibling" | "sibling" => sorted("sibling", a, b),
        "rel.child" | "parent" => (a, "parent".into(), b),
        "rel.mother" | "rel.father" => (b, "parent".into(), a),
        "employment.org" => (b, "works".into(), a),
        "works" => (a, "works".into(), b),
        "role.position" | "role.legal_rep" => (a, "works".into(), b),
        "ownership" => (b, "owner".into(), a),
        "owner" => (a, "owner".into(), b),
        "power_of_attorney" | "poa" => (a, "poa".into(), b),
        other => (a, other.into(), b),
    }
}

fn verbose() -> bool {
    std::env::var("LINKING_VERBOSE").is_ok()
}

#[test]
fn names_and_relations_are_read_from_papers() {
    let library = library();
    let name_of: HashMap<&str, String> = library
        .people
        .iter()
        .chain(&library.orgs)
        .map(|p| (p.id.as_str(), norm(&p.name)))
        .collect();
    let everybody: BTreeSet<&String> = name_of.values().collect();
    let all_names = |parties: &[Party], kind| -> Vec<KnownName> {
        let known = |p: &Party| KnownName {
            party: Uuid::new_v4(),
            kind,
            name: p.name.clone(),
        };
        parties.iter().map(known).collect()
    };
    let nobody = Directory::default();
    let mut known = all_names(&library.people, PartyKind::Person);
    known.extend(all_names(&library.orgs, PartyKind::Organization));
    let known = Directory::new(known);

    let mut tallies: BTreeMap<(&str, &str, &str), Tally> = BTreeMap::new();
    let mut rules: BTreeMap<&str, Tally> = BTreeMap::new();
    // As if somebody had answered every question truly so far, and what is believed without one.
    let mut answers: BTreeMap<&str, Tally> = BTreeMap::new();
    let mut unasked = Tally::default();
    for paper in &library.documents {
        let plain = without_accents(&paper.clean);
        let forms = [
            ("1 typed", &paper.clean),
            ("2 plain", &plain),
            ("3 scan", &paper.scan),
            ("4 photo", &paper.photo),
        ];
        let half: &str = &paper.half;
        let names = |ids: &[String]| -> BTreeSet<String> {
            ids.iter().map(|id| name_of[id.as_str()].clone()).collect()
        };
        let (people, orgs) = (names(&paper.people), names(&paper.orgs));
        let relations: BTreeSet<Relation> = paper
            .relations
            .iter()
            .map(|(a, kind, b)| told(kind, &name_of[a.as_str()], &name_of[b.as_str()]))
            .collect();
        for (form, text) in forms {
            let reading = read(text, &nobody);
            let of = |kind: PartyKind| -> BTreeSet<String> {
                let of_kind = reading.names.iter().filter(|n| n.kind == kind);
                // Offices that are in the papers but not in the library.
                let outside =
                    |n: &String| n.starts_with("so ") || n.starts_with("tong cong ty dien");
                of_kind
                    .map(|n| n.norm.clone())
                    .filter(|n| !outside(n))
                    .collect()
            };
            let (found, found_orgs) = (of(PartyKind::Person), of(PartyKind::Organization));
            let show = verbose() && half == "tuned" && form != "4 photo";
            if show && found != people {
                eprintln!(
                    "{} {form}: extra {:?}, missed {:?}",
                    paper.id,
                    found.difference(&people).collect::<Vec<_>>(),
                    people.difference(&found).collect::<Vec<_>>()
                );
            }
            if show && found_orgs != orgs {
                eprintln!(
                    "{} {form}: organisations extra {:?}, missed {:?}",
                    paper.id,
                    found_orgs.difference(&orgs).collect::<Vec<_>>(),
                    orgs.difference(&found_orgs).collect::<Vec<_>>()
                );
            }
            let mut add = |what, expected: &BTreeSet<String>, found: &BTreeSet<String>| {
                tallies
                    .entry((what, form, half))
                    .or_default()
                    .add(expected, found);
            };
            add("people", &people, &found);
            add("organisations", &orgs, &found_orgs);

            let listed = read(text, &known);
            let known_here: BTreeSet<String> =
                listed.names.iter().map(|n| n.norm.clone()).collect();
            let all: BTreeSet<String> = people.union(&orgs).cloned().collect();
            let only_known: BTreeSet<String> = known_here
                .into_iter()
                .filter(|n| everybody.contains(n))
                .collect();
            add("known names", &all, &only_known);

            let mut stated = BTreeSet::new();
            for s in &reading.stated {
                let (a, b) = (&reading.places[s.subject], &reading.places[s.object]);
                let relation = told(s.field, &a.norm, &b.norm);
                // Offices outside the library ("Sở Y tế") cannot be judged.
                if !everybody.contains(&relation.0) || !everybody.contains(&relation.2) {
                    continue;
                }
                let right = relations.contains(&relation);
                let answered = answers.entry(s.rule).or_default();
                if trust(answered.right as u64, answered.wrong as u64) == Trust::Trusted {
                    unasked.right += usize::from(right);
                    unasked.wrong += usize::from(!right);
                } else {
                    answered.right += usize::from(right);
                    answered.wrong += usize::from(!right);
                }
                if half == "tuned" {
                    let rule = rules.entry(s.rule).or_default();
                    rule.right += usize::from(right);
                    rule.wrong += usize::from(!right);
                }
                if show && !right {
                    eprintln!("{} {form}: {} says {relation:?}", paper.id, s.rule);
                }
                stated.insert(relation);
                let text = super::text::Text::new(text);
                let quote = text.slice(s.quote.start, s.quote.end);
                assert!(!quote.is_empty() && is_quoted(text.slice(0, text.len()), quote));
            }
            if show {
                for missed in relations.difference(&stated) {
                    eprintln!("{} {form}: not read {missed:?}", paper.id);
                }
            }
            tallies
                .entry(("relations", form, half))
                .or_default()
                .add(&relations, &stated);
        }
    }
    println!("{:14} {:8} {:6} precision recall", "", "", "");
    for ((what, form, half), t) in &tallies {
        println!(
            "{what:14} {form:8} {half:6} {:9.3} {:6.3}   {} right, {} wrong, {} missed",
            t.precision(),
            t.recall(),
            t.right,
            t.wrong,
            t.missed
        );
    }
    println!(
        "relations believed without asking: {} right, {} wrong",
        unasked.right, unasked.wrong
    );
    assert!(unasked.right > 0 && unasked.precision() >= 0.95);
    if verbose() {
        for (rule, t) in rules {
            println!("{rule:22} {:3} right {:3} wrong", t.right, t.wrong);
        }
    }
    for half in ["tuned", "held"] {
        let of = |what| tallies[&(what, "3 scan", half)];
        assert!(of("people").precision() >= 0.85, "{half} people");
        assert!(of("people").recall() >= 0.80, "{half} people");
        assert!(of("known names").recall() >= 0.95, "{half} known names");
        assert!(of("relations").precision() >= 0.75, "{half} relations");
    }
}
