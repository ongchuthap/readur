//! The whole archive as groups of records, for a first look.

use std::collections::{BTreeMap, HashMap};

use super::clusters::clusters;
use super::graph::{Graph, Id, Standing};

/// Fewer linked records than this are shown one by one.
const FEW: usize = 30;
const MAX_CLUSTERS: usize = 12;
/// Links each group keeps to others.
const MAX_LINKS: usize = 2;
/// Most records of one group shown at once.
pub const MAX_NODES: usize = 40;

#[derive(Debug, PartialEq)]
pub struct Group {
    /// The best linked first.
    pub members: Vec<Id>,
    pub papers: usize,
}

#[derive(Debug, Default)]
pub struct Overview {
    /// The largest groups; none when there are few records.
    pub groups: Vec<Group>,
    /// Between two of `groups`: how many links of their members.
    pub links: Vec<(usize, usize, u32)>,
    /// Groups not listed, and the records in them.
    pub small: (usize, usize),
    /// Confirmed records without a link.
    pub alone: usize,
    /// Every linked record, when there are few.
    pub nodes: Vec<Id>,
}

/// Every link between records that are wanted, with its weight: a relation weighs more than
/// papers in common, and one nobody confirmed less than one that is stated.
fn edges(graph: &Graph, open: &impl Fn(Id) -> bool, proposed: bool) -> Vec<(Id, Id, f64)> {
    let mut weights: BTreeMap<(Id, Id), f64> = BTreeMap::new();
    for relation in &graph.relations {
        let weight = match relation.standing {
            Standing::Stated => 5.0 / 3.0,
            Standing::Proposed if proposed => 1.0,
            Standing::Proposed => continue,
        };
        let (a, b) = (
            relation.from.min(relation.to),
            relation.from.max(relation.to),
        );
        if open(a) && open(b) && !graph.is_secret(relation) {
            let known = weights.entry((a, b)).or_default();
            *known = known.max(weight);
        }
    }
    let often = graph.often_together().iter();
    for pair in often.filter(|p| open(p.a) && open(p.b)) {
        let weight = 1.0 / (1.0 + 1.0 / (1.0 + pair.together.strength));
        *weights.entry((pair.a, pair.b)).or_default() += weight;
    }
    weights.into_iter().map(|((a, b), w)| (a, b, w)).collect()
}

/// All groups, the largest first, with their members by how well they are linked.
struct Grouped {
    groups: Vec<Vec<Id>>,
    edges: Vec<(Id, Id, f64)>,
}

fn grouped(graph: &Graph, open: &impl Fn(Id) -> bool, proposed: bool) -> Grouped {
    let edges = edges(graph, open, proposed);
    let mut degree = vec![0.0; graph.nodes.len()];
    for (a, b, weight) in &edges {
        degree[*a] += weight;
        degree[*b] += weight;
    }
    let mut groups = clusters(graph.nodes.len(), &edges);
    for group in &mut groups {
        group.sort_by(|a, b| {
            let rank = |p: Id| (graph.nodes[p].tentative, -degree[p]);
            let ((ta, da), (tb, db)) = (rank(*a), rank(*b));
            ta.cmp(&tb).then(da.total_cmp(&db)).then(a.cmp(b))
        });
    }
    Grouped { groups, edges }
}

pub fn overview(graph: &Graph, open: impl Fn(Id) -> bool, proposed: bool) -> Overview {
    let Grouped { groups, edges } = grouped(graph, &open, proposed);
    let linked: usize = groups.iter().map(Vec::len).sum();
    let mut overview = Overview::default();
    let mut group_of: HashMap<Id, usize> = HashMap::new();
    for (i, group) in groups.iter().enumerate() {
        group_of.extend(group.iter().map(|p| (*p, i)));
    }
    let lonely = |p: &Id| open(*p) && !graph.nodes[*p].tentative && !group_of.contains_key(p);
    overview.alone = (0..graph.nodes.len()).filter(lonely).count();
    if linked < FEW {
        overview.nodes = groups.into_iter().flatten().collect();
        return overview;
    }
    let listed = groups.len().min(MAX_CLUSTERS);
    let rest = &groups[listed..];
    overview.small = (rest.len(), rest.iter().map(Vec::len).sum());

    let mut between: BTreeMap<(usize, usize), u32> = BTreeMap::new();
    for (a, b, _) in &edges {
        let (x, y) = (group_of[a], group_of[b]);
        if x != y && x.max(y) < listed {
            *between.entry((x.min(y), x.max(y))).or_default() += 1;
        }
    }
    let mut between: Vec<(usize, usize, u32)> =
        between.into_iter().map(|((a, b), n)| (a, b, n)).collect();
    between.sort_by_key(|(a, b, n)| (std::cmp::Reverse(*n), *a, *b));
    let mut kept = vec![0; listed];
    for (a, b, n) in between {
        if kept[a] < MAX_LINKS && kept[b] < MAX_LINKS {
            kept[a] += 1;
            kept[b] += 1;
            overview.links.push((a, b, n));
        }
    }
    overview.groups = groups
        .into_iter()
        .take(listed)
        .map(|members| Group {
            papers: graph.papers_about(&members),
            members,
        })
        .collect();
    overview
}

/// The members of the group a record is in, the best linked first.
pub fn group_of(
    graph: &Graph,
    party: Id,
    open: impl Fn(Id) -> bool,
    proposed: bool,
) -> Option<Vec<Id>> {
    let groups = grouped(graph, &open, proposed).groups;
    groups.into_iter().find(|g| g.contains(&party))
}

#[cfg(test)]
mod tests {
    use super::super::graph::sample::*;
    use super::*;

    /// `count` families of five, each mother knowing the next family's.
    fn families(count: usize) -> Graph {
        let mut relations = Vec::new();
        for family in 0..count {
            let mother = family * 5;
            relations.push(relation(mother, "rel.spouse", mother + 1));
            for child in 2..5 {
                relations.push(relation(mother + child, "rel.mother", mother));
                relations.push(relation(mother + child, "rel.father", mother + 1));
            }
            if family + 1 < count {
                relations.push(relation(mother, "rel.friend", mother + 5));
            }
        }
        graph(
            people(count * 5 + 3),
            vec![paper(1, &[0, 1]), paper(2, &[5])],
            relations,
        )
    }

    #[test]
    fn few_records_are_shown_themselves() {
        let overview = overview(&families(5), |_| true, true);
        assert_eq!((overview.nodes.len(), overview.groups.len()), (25, 0));
        assert_eq!(overview.alone, 3);
    }

    #[test]
    fn many_are_shown_in_groups_named_after_the_best_linked() {
        let overview = overview(&families(15), |_| true, true);
        assert_eq!((overview.groups.len(), overview.small), (12, (3, 15)));
        assert!(overview
            .groups
            .iter()
            .all(|g| g.members.len() == 5 && g.members[0] % 5 == 0));
        let first = overview
            .groups
            .iter()
            .position(|g| g.members[0] == 0)
            .unwrap();
        assert_eq!(overview.groups[first].papers, 1);
        let mut links = [0; 12];
        for (a, b, n) in &overview.links {
            assert_eq!(*n, 1);
            links[*a] += 1;
            links[*b] += 1;
        }
        assert!(links.iter().all(|l| *l <= 2) && overview.links.len() >= 10);
    }

    #[test]
    fn who_is_left_out_links_nobody() {
        let graph = families(3);
        let overview = overview(&graph, |p| p != 5, true);
        assert_eq!(overview.nodes.len(), 14);
        let group = group_of(&graph, 1, |p| p != 5, true).unwrap();
        assert_eq!(group.len(), 5);
        assert_eq!(group_of(&graph, 16, |_| true, true), None);
    }
}
