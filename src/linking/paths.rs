//! How two records are linked through others.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, HashSet};

use super::graph::{Graph, Id, Standing, Together};

/// Most steps of one way, and most ways shown.
pub const MAX_STEPS: usize = 4;
const MAX_WAYS: usize = 3;

/// The links that can be walked, each with its cost.
pub struct Roads {
    from: HashMap<Id, Vec<(Id, f64)>>,
}

impl Roads {
    /// Stated relations are the shortest; the more often two appear together, the shorter.
    /// Proposed relations count as one step. `open` leaves records and secret relations out.
    pub fn new(graph: &Graph, open: impl Fn(Id) -> bool, reveal: bool, suggested: bool) -> Self {
        let mut costs: HashMap<(Id, Id), f64> = HashMap::new();
        let mut road = |a: Id, b: Id, cost: f64| {
            let known = costs.entry((a.min(b), a.max(b))).or_insert(cost);
            *known = known.min(cost);
        };
        for relation in &graph.relations {
            let cost = match relation.standing {
                Standing::Stated => 0.6,
                Standing::Proposed if suggested => 1.0,
                Standing::Proposed => continue,
            };
            if reveal || !graph.is_secret(relation) {
                road(relation.from, relation.to, cost);
            }
        }
        for pair in graph.often_together(&open) {
            let Together { strength, .. } = pair.together;
            road(pair.a, pair.b, 1.0 + 1.0 / (1.0 + strength));
        }
        let mut from: HashMap<Id, Vec<(Id, f64)>> = HashMap::new();
        for ((a, b), cost) in costs {
            if open(a) && open(b) {
                from.entry(a).or_default().push((b, cost));
                from.entry(b).or_default().push((a, cost));
            }
        }
        for roads in from.values_mut() {
            roads.sort_by_key(|(to, _)| *to);
        }
        Self { from }
    }

    fn at(&self, party: Id) -> &[(Id, f64)] {
        self.from.get(&party).map_or(&[], Vec::as_slice)
    }

    /// Passing through somebody who knows everybody explains little.
    fn passage(&self, party: Id) -> f64 {
        0.5 * (self.at(party).len().max(1) as f64).log2()
    }

    /// The cheapest ways between two records, the best first. A later way uses none of the
    /// records an earlier one went through, nor the direct link once it was shown.
    pub fn between(&self, from: Id, to: Id) -> Vec<Vec<Id>> {
        let mut used: HashSet<Id> = HashSet::new();
        let mut direct = true;
        let mut ways = Vec::new();
        while ways.len() < MAX_WAYS {
            let Some(way) = self.cheapest(from, to, &used, direct) else {
                break;
            };
            used.extend(&way[1..way.len() - 1]);
            direct &= way.len() > 2;
            ways.push(way);
        }
        ways
    }

    fn cheapest(&self, from: Id, to: Id, used: &HashSet<Id>, direct: bool) -> Option<Vec<Id>> {
        // The best cost of reaching a record in so many steps.
        let mut best: HashMap<(Id, usize), f64> = HashMap::new();
        let mut before: HashMap<(Id, usize), Id> = HashMap::new();
        let mut heap = BinaryHeap::from([Reached {
            cost: 0.0,
            at: from,
            steps: 0,
        }]);
        while let Some(Reached { cost, at, steps }) = heap.pop() {
            if at == to {
                let mut way = vec![to];
                let mut place = (to, steps);
                while place.1 > 0 {
                    let previous = before[&place];
                    way.push(previous);
                    place = (previous, place.1 - 1);
                }
                way.reverse();
                return Some(way);
            }
            if steps == MAX_STEPS || best.get(&(at, steps)).is_some_and(|b| *b < cost) {
                continue;
            }
            let leaving = if at == from { 0.0 } else { self.passage(at) };
            for (next, step) in self.at(at) {
                if used.contains(next) || *next == from || !direct && at == from && *next == to {
                    continue;
                }
                let cost = cost + leaving + step;
                let place = (*next, steps + 1);
                if best.get(&place).is_none_or(|b| cost < *b) {
                    best.insert(place, cost);
                    before.insert(place, at);
                    heap.push(Reached {
                        cost,
                        at: *next,
                        steps: steps + 1,
                    });
                }
            }
        }
        None
    }
}

#[derive(PartialEq)]
struct Reached {
    cost: f64,
    at: Id,
    steps: usize,
}

impl Eq for Reached {}

impl PartialOrd for Reached {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// The cheapest comes out of the heap first.
impl Ord for Reached {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .cost
            .total_cmp(&self.cost)
            .then(other.steps.cmp(&self.steps))
            .then(other.at.cmp(&self.at))
    }
}

#[cfg(test)]
mod tests {
    use super::super::graph::sample::*;
    use super::*;

    #[test]
    fn the_best_way_goes_through_those_who_know_few() {
        // 0 and 1 both know 2, who knows six others, and 3, who knows nobody else.
        let mut relations = vec![
            relation(0, "rel.friend", 2),
            relation(2, "rel.friend", 1),
            relation(0, "rel.friend", 3),
            relation(3, "rel.friend", 1),
        ];
        relations.extend((4..10).map(|i| relation(2, "rel.friend", i)));
        let graph = graph(people(10), Vec::new(), relations);
        let ways = Roads::new(&graph, |_| true, false, true).between(0, 1);
        assert_eq!(ways, [vec![0, 3, 1], vec![0, 2, 1]]);
        let without = Roads::new(&graph, |p| p != 3, false, true).between(0, 1);
        assert_eq!(without, [vec![0, 2, 1]]);
    }

    #[test]
    fn a_direct_link_comes_first_and_other_ways_follow() {
        let relations = vec![
            relation(0, "rel.spouse", 1),
            relation(0, "rel.child", 2),
            relation(1, "rel.child", 2),
        ];
        let graph = graph(people(3), Vec::new(), relations);
        let ways = Roads::new(&graph, |_| true, false, true).between(0, 1);
        assert_eq!(ways, [vec![0, 1], vec![0, 2, 1]]);
    }

    #[test]
    fn five_steps_are_too_far() {
        let chain = |n: usize| {
            let relations = (0..n).map(|i| relation(i, "rel.friend", i + 1)).collect();
            let graph = graph(people(n + 1), Vec::new(), relations);
            Roads::new(&graph, |_| true, false, true)
                .between(0, n)
                .len()
        };
        assert_eq!((chain(4), chain(5)), (1, 0));
    }

    #[test]
    fn secret_and_unconfirmed_relations_are_walked_only_when_wanted() {
        let mut proposed = relation(1, "rel.friend", 2);
        proposed.standing = Standing::Proposed;
        let mut nodes = people(3);
        nodes[0].kind = crate::parties::catalogue::PartyKind::Organization;
        let graph = graph(
            nodes,
            Vec::new(),
            vec![relation(1, "insurance", 0), proposed],
        );
        let ways = |reveal, suggested| {
            Roads::new(&graph, |_| true, reveal, suggested)
                .between(0, 2)
                .len()
        };
        assert_eq!(
            (ways(true, true), ways(false, true), ways(true, false)),
            (1, 0, 0)
        );
    }
}
