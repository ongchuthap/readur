//! Who is worth showing around one record, and the lines among them.

use std::cmp::Reverse;
use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;
use utoipa::ToSchema;

use super::graph::{Graph, Id, Relation, Standing, Together};

/// Most lines among the neighbours. A picture shows fewer; all of one record are shown when it
/// is picked.
const MAX_LINES: usize = 200;

/// What brings a record next to another.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ToSchema, TS,
)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum LinkGroup {
    Family,
    /// Employment, offices and ownership.
    Work,
    /// Any other relation.
    Other,
    /// Only papers and photos.
    Papers,
}

#[derive(Debug, Clone)]
pub struct Wanted {
    pub limit: usize,
    /// All when empty.
    pub groups: Vec<LinkGroup>,
    /// Only what held or happened in this year.
    pub year: Option<i32>,
    /// What papers say and nobody confirmed.
    pub proposed: bool,
    pub secret: bool,
    /// Those met in one paper only.
    pub once: bool,
}

impl Default for Wanted {
    fn default() -> Self {
        Self {
            limit: 24,
            groups: Vec::new(),
            year: None,
            proposed: true,
            secret: false,
            once: false,
        }
    }
}

/// Everything that links two records, the one asked about first.
#[derive(Debug, Clone)]
pub struct Line<'g> {
    pub a: Id,
    pub b: Id,
    pub relations: Vec<&'g Relation>,
    pub together: Together,
}

impl Line<'_> {
    pub fn standing(&self) -> Option<Standing> {
        self.relations.iter().map(|r| r.standing).max()
    }

    pub fn group(&self) -> LinkGroup {
        if self.relations.iter().any(|r| r.is_family()) {
            LinkGroup::Family
        } else if self.relations.iter().any(|r| r.is_work()) {
            LinkGroup::Work
        } else if self.relations.is_empty() {
            LinkGroup::Papers
        } else {
            LinkGroup::Other
        }
    }

    /// What is stated and still holds comes first, then what ended, what is only proposed, and
    /// those often seen together, by how much.
    fn rank(&self) -> (u8, Reverse<i64>, Reverse<Option<chrono::NaiveDate>>) {
        let stated = |ended: bool| {
            let fits = |r: &&Relation| r.standing == Standing::Stated && r.ended == ended;
            self.relations.iter().copied().any(|r| fits(&r))
        };
        let step = if stated(false) {
            0
        } else if stated(true) {
            1
        } else if !self.relations.is_empty() {
            2
        } else if self.together.sure {
            3
        } else {
            4
        };
        let strength = (self.together.strength * 1e6) as i64;
        (step, Reverse(strength), Reverse(self.together.last))
    }
}

/// The neighbours of one record.
#[derive(Debug, Default)]
pub struct Ring<'g> {
    /// Lines from the center, in the order they are worth showing.
    pub shown: Vec<Line<'g>>,
    /// Neighbours beyond the limit.
    pub hidden: Vec<Id>,
    pub groups: HashMap<LinkGroup, u32>,
    pub once: u32,
    pub secret: u32,
}

/// The relations of `party` that are wanted, by the other one, and how many are secret.
fn relations<'g>(
    graph: &'g Graph,
    party: Id,
    wanted: &Wanted,
) -> (HashMap<Id, Vec<&'g Relation>>, u32) {
    let mut found: HashMap<Id, Vec<&Relation>> = HashMap::new();
    let mut secret = 0;
    for relation in graph.relations_of(party) {
        if relation.standing == Standing::Proposed && !wanted.proposed
            || wanted.year.is_some_and(|y| !relation.holds_in(y))
            || graph.nodes[relation.other(party)].off
        {
            continue;
        }
        if !wanted.secret && graph.is_secret(relation) {
            secret += 1;
            continue;
        }
        found
            .entry(relation.other(party))
            .or_default()
            .push(relation);
    }
    (found, secret)
}

fn met(graph: &Graph, party: Id, wanted: &Wanted) -> HashMap<Id, Together> {
    match wanted.year {
        Some(year) => graph.together_in(party, year),
        None => graph.together_with(party),
    }
}

/// The line between two records with everything that is wanted.
pub fn line<'g>(graph: &'g Graph, a: Id, b: Id, wanted: &Wanted) -> Line<'g> {
    Line {
        a,
        b,
        relations: relations(graph, a, wanted).0.remove(&b).unwrap_or_default(),
        together: met(graph, a, wanted).remove(&b).unwrap_or_default(),
    }
}

/// Everybody around `center`. Someone met once is only counted, and so is no one who is in
/// papers with everybody.
pub fn around<'g>(graph: &'g Graph, center: Id, wanted: &Wanted) -> Ring<'g> {
    let mut ring = Ring::default();
    let (mut related, secret) = relations(graph, center, wanted);
    ring.secret = secret;
    let mut met = met(graph, center, wanted);
    let mut lines: Vec<Line> = related
        .drain()
        .map(|(b, relations)| Line {
            a: center,
            b,
            relations,
            together: met.remove(&b).unwrap_or_default(),
        })
        .collect();
    for (b, together) in met {
        if graph.nodes[b].off || !together.sure && graph.is_everywhere(b) {
            continue;
        }
        if together.papers + together.sessions < 2 {
            ring.once += 1;
            if !wanted.once {
                continue;
            }
        }
        lines.push(Line {
            a: center,
            b,
            relations: Vec::new(),
            together,
        });
    }
    lines.retain(|l| wanted.groups.is_empty() || wanted.groups.contains(&l.group()));
    for line in &lines {
        *ring.groups.entry(line.group()).or_default() += 1;
    }
    lines.sort_by_key(|l| (l.rank(), l.b));
    ring.hidden = lines
        .split_off(lines.len().min(wanted.limit))
        .iter()
        .map(|l| l.b)
        .collect();
    ring.shown = lines;
    ring
}

/// The lines among a few records, in the order they are worth drawing.
pub fn among<'g>(graph: &'g Graph, parties: &[Id], wanted: &Wanted) -> Vec<Line<'g>> {
    let mut lines = Vec::new();
    for (i, a) in parties.iter().enumerate() {
        let (mut related, _) = relations(graph, *a, wanted);
        let met = met(graph, *a, wanted);
        for b in &parties[i + 1..] {
            let relations = related.remove(b).unwrap_or_default();
            let together = met.get(b).copied().unwrap_or_default();
            let often = together.papers + together.sessions >= 2
                && (together.sure || !graph.is_everywhere(*a) && !graph.is_everywhere(*b));
            if !relations.is_empty() || often {
                lines.push(Line {
                    a: *a,
                    b: *b,
                    relations,
                    together,
                });
            }
        }
    }
    lines.sort_by_key(|l| (l.rank(), l.a, l.b));
    lines.truncate(MAX_LINES);
    lines
}

#[cfg(test)]
mod tests {
    use super::super::graph::sample::*;
    use super::*;

    fn others(ring: &Ring) -> Vec<Id> {
        ring.shown.iter().map(|l| l.b).collect()
    }

    /// 0 is married to 1, worked with 2, is proposed as 3's child, is in three papers with 4, in
    /// two with 5 and in one with 6; 7 is a priest.
    fn archive() -> Graph {
        let mut worked = relation(0, "rel.colleague", 2);
        worked.ended = true;
        worked.end_day = Some(day(2019, 1, 1));
        let mut child = relation(0, "rel.mother", 3);
        child.standing = Standing::Proposed;
        let mut papers: Vec<_> = (0..3).map(|i| paper(i, &[0, 4])).collect();
        papers.extend((3..5).map(|i| paper(i, &[0, 5])));
        papers.push(paper(5, &[0, 6]));
        papers.extend((6..200).map(|i| paper(i, &[10 + i])));
        let relations = vec![
            child,
            worked,
            relation(0, "rel.spouse", 1),
            relation(0, "congregation", 7),
        ];
        graph(people(220), papers, relations)
    }

    #[test]
    fn what_is_stated_comes_before_what_is_only_seen() {
        let graph = archive();
        let ring = around(&graph, 0, &Wanted::default());
        assert_eq!(others(&ring), [1, 2, 3, 4, 5]);
        assert_eq!((ring.once, ring.secret, ring.hidden.len()), (1, 1, 0));
        assert_eq!(ring.groups[&LinkGroup::Family], 2);
        assert_eq!(ring.groups[&LinkGroup::Papers], 2);
        assert_eq!(ring.shown[2].standing(), Some(Standing::Proposed));
    }

    #[test]
    fn what_was_not_asked_for_stays_out() {
        let graph = archive();
        let sure = Wanted {
            proposed: false,
            limit: 2,
            ..Default::default()
        };
        let ring = around(&graph, 0, &sure);
        assert_eq!((others(&ring), ring.hidden.len()), (vec![1, 2], 2));
        let family = Wanted {
            groups: vec![LinkGroup::Family],
            ..Default::default()
        };
        assert_eq!(others(&around(&graph, 0, &family)), [1, 3]);
        let now = Wanted {
            year: Some(2024),
            ..Default::default()
        };
        assert_eq!(others(&around(&graph, 0, &now)), [1, 3]);
        let everything = Wanted {
            secret: true,
            once: true,
            ..Default::default()
        };
        assert_eq!(
            others(&around(&graph, 0, &everything)),
            [1, 7, 2, 3, 4, 5, 6]
        );
    }

    #[test]
    fn a_secret_relation_is_kept_from_the_other_end_too() {
        let graph = archive();
        let ring = around(&graph, 7, &Wanted::default());
        assert_eq!((ring.shown.len(), ring.secret), (0, 1));
    }

    #[test]
    fn a_record_taken_off_the_diagram_is_on_none() {
        let mut nodes = people(4);
        nodes[1].off = true;
        let relations = vec![relation(0, "rel.spouse", 1), relation(2, "rel.father", 0)];
        let graph = graph(
            nodes,
            vec![paper(1, &[0, 1, 2]), paper(2, &[0, 1, 2])],
            relations,
        );
        assert_eq!(others(&around(&graph, 0, &Wanted::default())), [2]);
    }

    #[test]
    fn neighbours_are_linked_among_themselves() {
        let relations = vec![relation(1, "rel.child", 2)];
        let papers = vec![paper(1, &[2, 3]), paper(2, &[2, 3]), paper(3, &[1, 3])];
        let graph = graph(people(4), papers, relations);
        let lines = among(&graph, &[1, 2, 3], &Wanted::default());
        let pairs: Vec<(Id, Id)> = lines.iter().map(|l| (l.a, l.b)).collect();
        assert_eq!(pairs, [(1, 2), (2, 3)]);
    }
}
