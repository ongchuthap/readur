//! How well names are given to records, over an invented library of 160 scanned papers about 300
//! people, 20 pairs of whom have the same name. `-- --nocapture` prints the figures. The rules
//! and weights were tuned on the papers marked "tuned"; the others only measure.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use readur::models::parties::{MentionAction, SettleMention};
use readur::parties::catalogue::PartyKind;
use readur::services::{linking::worker, parties};
use readur::test_utils::{document_helpers, TestContext};
use readur::AppState;

#[derive(Deserialize)]
struct Library {
    people: Vec<Party>,
    orgs: Vec<Party>,
    twins: Vec<(String, String)>,
    documents: Vec<Paper>,
}

#[derive(Deserialize)]
struct Party {
    id: String,
    name: String,
    /// What the address book says of them; none when they are not in it.
    record: Option<BTreeMap<String, String>>,
}

#[derive(Deserialize)]
struct Paper {
    id: String,
    half: String,
    scan: String,
    people: Vec<String>,
    orgs: Vec<String>,
}

impl Paper {
    fn has(&self, party: &str) -> bool {
        self.people.iter().chain(&self.orgs).any(|p| p == party)
    }
}

struct Archive<'a> {
    state: &'a AppState,
    user: Uuid,
    library: &'a Library,
    /// The library's id of each record.
    records: HashMap<Uuid, &'a str>,
    papers: HashMap<Uuid, &'a Paper>,
}

/// A name in a paper that was given to a record: which record, and who it really is.
struct Linked<'a> {
    paper: &'a Paper,
    record: &'a str,
    right: bool,
    by: String,
}

impl<'a> Archive<'a> {
    async fn new(ctx: &'a TestContext, library: &'a Library) -> Self {
        let state = ctx.state().as_ref();
        let user = ctx.auth_helper().create_admin_user().await.user_response.id;
        let mut archive = Self {
            state,
            user,
            library,
            records: HashMap::new(),
            papers: HashMap::new(),
        };
        let people = library.people.iter().map(|p| (PartyKind::Person, p));
        let orgs = library.orgs.iter().map(|p| (PartyKind::Organization, p));
        for (kind, party) in people.chain(orgs) {
            let Some(facts) = &party.record else { continue };
            let facts: Vec<Value> = facts
                .iter()
                .map(|(field, value)| json!({ "field": field, "value": value }))
                .collect();
            let facts = serde_json::from_value(json!(facts)).unwrap();
            let made = parties::create(state, user, kind, &party.name, facts).await;
            let made = made.unwrap();
            archive.records.insert(made.id, &party.id);
        }
        for paper in &library.documents {
            let mut doc = document_helpers::create_test_document(user);
            doc.file_hash = Some(Uuid::new_v4().simple().to_string());
            doc.original_filename = format!("{}.pdf", paper.id);
            doc.content = None;
            doc.ocr_text = Some(paper.scan.clone());
            let made = state.db.create_document(doc).await.unwrap();
            archive.papers.insert(made.id, paper);
        }
        archive.read().await;
        archive
    }

    /// Lets the background read and link what is due.
    async fn read(&self) {
        while worker::look(&self.state.db).await.unwrap().is_some() {}
    }

    async fn linked(&self) -> Vec<Linked<'a>> {
        let rows: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT e.document_id, COALESCE(p.merged_into, p.id), e.settled_by
             FROM document_entities e JOIN parties p ON p.id = e.party_id
             WHERE NOT p.tentative AND e.kind IN ('person', 'organization')
             ORDER BY e.document_id, e.kind, e.norm",
        )
        .fetch_all(&self.state.db.pool)
        .await
        .unwrap();
        let read = |(document, record, by): (Uuid, Uuid, String)| {
            let (paper, record) = (self.papers[&document], self.records[&record]);
            let right = paper.has(record);
            Linked {
                paper,
                record,
                right,
                by,
            }
        };
        rows.into_iter().map(read).collect()
    }

    /// Answers every question the way its owner would; those about a name two people have can
    /// not be answered for all papers at once and stay open. Returns how many were answered.
    async fn answer_all(&mut self) -> usize {
        let mut answered = 0;
        let mut open = HashSet::new();
        loop {
            let review = parties::review(self.state, self.user, None, false).await;
            let review = review.unwrap();
            let next = review
                .mentions
                .into_iter()
                .find(|m| !open.contains(&(m.kind, m.name.clone())));
            let Some(mention) = next else { return answered };
            open.insert((mention.kind, mention.name.clone()));
            let norm = readur::linking::text::norm(&mention.name);
            let own = match mention.kind {
                PartyKind::Person => &self.library.people,
                PartyKind::Organization => &self.library.orgs,
            };
            let meant: Vec<&Party> = own
                .iter()
                .filter(|p| readur::linking::text::norm(&p.name) == norm)
                .collect();
            let known = |id: &str| {
                self.records
                    .iter()
                    .find(|(_, r)| **r == id)
                    .map(|(id, _)| *id)
            };
            let (action, party_id) = match answer(&meant, known) {
                Answer::Unclear => continue,
                Answer::Nobody => (MentionAction::Ignore, None),
                Answer::New => (MentionAction::Create, None),
                Answer::Known(id) => (MentionAction::Link, Some(id)),
            };
            let decision = SettleMention {
                kind: mention.kind,
                name: mention.name,
                action,
                party_id,
            };
            let made = parties::settle(self.state, self.user, decision).await;
            if let (Some(made), None, [one]) = (made.unwrap(), party_id, &meant[..]) {
                self.records.insert(made.id, &one.id);
            }
            answered += 1;
        }
    }
}

enum Answer {
    Unclear,
    Nobody,
    New,
    Known(Uuid),
}

fn answer(meant: &[&Party], known: impl Fn(&str) -> Option<Uuid>) -> Answer {
    match meant {
        [] => Answer::Nobody,
        [one] => known(&one.id).map_or(Answer::New, Answer::Known),
        _ => Answer::Unclear,
    }
}

struct Figures {
    links: usize,
    wrong: usize,
    pairs: f64,
    b_cubed: f64,
    recall: f64,
}

fn share(right: usize, all: usize) -> f64 {
    right as f64 / all.max(1) as f64
}

impl Archive<'_> {
    /// Over the papers of one half: links that are right, pairs of names of one record that are
    /// one person, the same weighed by name, and how many of the known were linked.
    fn measure(&self, linked: &[Linked], half: &str) -> Figures {
        let here: Vec<&Linked> = linked.iter().filter(|l| l.paper.half == half).collect();
        let mut groups: HashMap<&str, Vec<bool>> = HashMap::new();
        for link in &here {
            groups.entry(link.record).or_default().push(link.right);
        }
        // Every wrong one is somebody else.
        let (mut same, mut pairs, mut b_cubed) = (0, 0, 0.0);
        for group in groups.values() {
            let right = group.iter().filter(|r| **r).count();
            pairs += group.len() * (group.len() - 1) / 2;
            same += right * right.saturating_sub(1) / 2;
            b_cubed += (right * right + (group.len() - right)) as f64 / group.len() as f64;
        }
        let in_book: HashSet<&str> = self.records.values().copied().collect();
        let papers = self.library.documents.iter().filter(|p| p.half == half);
        let expected: usize = papers
            .map(|p| {
                p.people
                    .iter()
                    .filter(|p| in_book.contains(p.as_str()))
                    .count()
            })
            .sum();
        let people: HashSet<(&str, &str)> = here
            .iter()
            .filter(|l| l.right && l.record.starts_with('p'))
            .map(|l| (l.paper.id.as_str(), l.record))
            .collect();
        Figures {
            links: here.len(),
            wrong: here.iter().filter(|l| !l.right).count(),
            pairs: if pairs == 0 { 1.0 } else { share(same, pairs) },
            b_cubed: b_cubed / here.len().max(1) as f64,
            recall: share(people.len(), expected),
        }
    }

    fn check(&self, stage: &str, linked: &[Linked]) {
        let twins: HashSet<&str> = self
            .library
            .twins
            .iter()
            .flat_map(|(a, b)| [a.as_str(), b.as_str()])
            .collect();
        for half in ["tuned", "held"] {
            let f = self.measure(linked, half);
            println!(
                "{stage}, {half}: {} links, {} wrong; pairs {:.3}, B3 {:.3}; people of the address book found {:.3}",
                f.links, f.wrong, f.pairs, f.b_cubed, f.recall
            );
            assert!(share(f.links - f.wrong, f.links) >= 0.99, "{stage}, {half}");
            assert!(f.pairs >= 0.99 && f.b_cubed >= 0.99, "{stage}, {half}");
        }
        let mixed: Vec<&str> = linked
            .iter()
            .filter(|l| !l.right && twins.contains(l.record))
            .map(|l| l.paper.id.as_str())
            .collect();
        assert!(
            mixed.is_empty(),
            "{stage}: people of one name mixed up in {mixed:?}"
        );
    }
}

#[tokio::test]
async fn names_are_given_to_the_right_records() {
    let library: Library = serde_json::from_str(include_str!("data/linking/library.json")).unwrap();
    let ctx = TestContext::new().await;
    let mut archive = Archive::new(&ctx, &library).await;
    let linked = archive.linked().await;
    if std::env::var("LINKING_VERBOSE").is_ok() {
        for l in linked
            .iter()
            .filter(|l| !l.right && l.paper.half == "tuned")
        {
            println!("wrong in {}: {} by {}", l.paper.id, l.record, l.by);
        }
    }
    archive.check("by itself", &linked);

    let review = parties::review(archive.state, archive.user, None, false).await;
    let questions = review.unwrap().mention_total;
    println!(
        "{questions} questions after {} papers",
        library.documents.len()
    );
    let answered = archive.answer_all().await;
    archive.read().await;
    println!("{answered} answered");
    let linked = archive.linked().await;
    archive.check("after the answers", &linked);
}
