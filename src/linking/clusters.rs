//! Groups of records that have more to do with each other than with the rest: Louvain's method
//! (Blondel et al., 2008) in a fixed order, so the same archive always gives the same groups.

use std::collections::{BTreeMap, HashMap};

/// A larger group is split once more from within.
const TOO_LARGE: usize = 60;
const MAX_PASSES: usize = 20;

/// Links of one record: `(other, weight)`, sorted by the other.
type Links = Vec<Vec<(usize, f64)>>;

/// The groups of a weighted graph of `count` records, largest first, the members in order. Those
/// without a link are in no group.
pub fn clusters(count: usize, edges: &[(usize, usize, f64)]) -> Vec<Vec<usize>> {
    let groups = split(count, edges);
    let mut found = Vec::new();
    for group in groups {
        if group.len() <= TOO_LARGE {
            found.push(group);
            continue;
        }
        let place: HashMap<usize, usize> = group.iter().enumerate().map(|(i, p)| (*p, i)).collect();
        let inside: Vec<(usize, usize, f64)> = edges
            .iter()
            .filter_map(|(a, b, w)| Some((*place.get(a)?, *place.get(b)?, *w)))
            .collect();
        let parts = split(group.len(), &inside);
        found.extend(
            parts
                .into_iter()
                .map(|part| part.into_iter().map(|i| group[i]).collect()),
        );
    }
    found.sort_by_key(|g: &Vec<usize>| (std::cmp::Reverse(g.len()), g[0]));
    found
}

/// One run of the method, with groups that fell apart divided.
fn split(count: usize, edges: &[(usize, usize, f64)]) -> Vec<Vec<usize>> {
    let mut links = links_of(count, edges);
    let original = links.clone();
    let mut group_of: Vec<usize> = (0..count).collect();
    loop {
        let (moved, communities) = assign(&links);
        if !moved {
            break;
        }
        let numbers = numbered(&communities);
        for group in &mut group_of {
            *group = numbers[&communities[*group]];
        }
        links = folded(&links, &communities, &numbers);
    }
    connected(&original, &group_of)
}

fn links_of(count: usize, edges: &[(usize, usize, f64)]) -> Links {
    let mut links = vec![BTreeMap::new(); count];
    for (a, b, weight) in edges {
        if a != b && *weight > 0.0 {
            *links[*a].entry(*b).or_insert(0.0) += weight;
            *links[*b].entry(*a).or_insert(0.0) += weight;
        }
    }
    links.into_iter().map(|l| l.into_iter().collect()).collect()
}

/// Moves each record to the neighbouring group it fits best until none moves.
fn assign(links: &Links) -> (bool, Vec<usize>) {
    let degree: Vec<f64> = links
        .iter()
        .map(|l| l.iter().map(|(_, w)| w).sum())
        .collect();
    let total: f64 = degree.iter().sum();
    let mut group: Vec<usize> = (0..links.len()).collect();
    let mut weight = degree.clone();
    let mut moved_ever = false;
    if total == 0.0 {
        return (false, group);
    }
    for _ in 0..MAX_PASSES {
        let mut moved = false;
        for i in 0..links.len() {
            let own = group[i];
            let mut towards: BTreeMap<usize, f64> = BTreeMap::from([(own, 0.0)]);
            for (other, w) in &links[i] {
                if *other != i {
                    *towards.entry(group[*other]).or_default() += w;
                }
            }
            weight[own] -= degree[i];
            let gain = |g: usize, w: f64| w - weight[g] * degree[i] / total;
            let stay = gain(own, towards[&own]);
            let mut best = (own, stay);
            for (g, w) in &towards {
                let gain = gain(*g, *w);
                if gain > best.1 + 1e-9 {
                    best = (*g, gain);
                }
            }
            weight[best.0] += degree[i];
            if best.0 != own {
                group[i] = best.0;
                moved = true;
                moved_ever = true;
            }
        }
        if !moved {
            break;
        }
    }
    (moved_ever, group)
}

/// Numbers the groups from 0 in the order they first occur.
fn numbered(groups: &[usize]) -> HashMap<usize, usize> {
    let mut numbers = HashMap::new();
    for group in groups {
        let next = numbers.len();
        numbers.entry(*group).or_insert(next);
    }
    numbers
}

/// The graph with each group as one record, keeping the links inside as links to itself.
fn folded(links: &Links, groups: &[usize], numbers: &HashMap<usize, usize>) -> Links {
    let mut folded = vec![BTreeMap::new(); numbers.len()];
    for (i, own) in links.iter().enumerate() {
        let from = numbers[&groups[i]];
        for (other, w) in own {
            *folded[from].entry(numbers[&groups[*other]]).or_insert(0.0) += w;
        }
    }
    folded
        .into_iter()
        .map(|l| l.into_iter().collect())
        .collect()
}

/// The groups as lists, one whose members do not all hang together divided into its parts.
fn connected(links: &Links, group_of: &[usize]) -> Vec<Vec<usize>> {
    let mut seen = vec![false; links.len()];
    let mut groups = Vec::new();
    for start in 0..links.len() {
        if seen[start] || links[start].is_empty() {
            continue;
        }
        let mut members = vec![start];
        let mut next = 0;
        seen[start] = true;
        while let Some(&member) = members.get(next) {
            next += 1;
            for (other, _) in &links[member] {
                if !seen[*other] && group_of[*other] == group_of[start] {
                    seen[*other] = true;
                    members.push(*other);
                }
            }
        }
        members.sort_unstable();
        groups.push(members);
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Everybody of `from..to` linked with everybody else.
    fn clique(from: usize, to: usize) -> Vec<(usize, usize, f64)> {
        let pairs = (from..to).flat_map(|a| (a + 1..to).map(move |b| (a, b, 1.0)));
        pairs.collect()
    }

    #[test]
    fn cliques_with_a_bridge_are_groups_of_their_own() {
        let mut edges = clique(0, 5);
        edges.extend(clique(5, 9));
        edges.push((4, 5, 0.5));
        let groups = clusters(10, &edges);
        assert_eq!(groups, [vec![0, 1, 2, 3, 4], vec![5, 6, 7, 8]]);
        edges.reverse();
        assert_eq!(clusters(10, &edges), groups);
    }

    #[test]
    fn strong_links_outweigh_many_weak_ones() {
        let edges = [
            (0, 1, 5.0),
            (2, 3, 5.0),
            (0, 2, 0.2),
            (1, 3, 0.2),
            (0, 3, 0.2),
        ];
        assert_eq!(clusters(4, &edges), [vec![0, 1], vec![2, 3]]);
    }

    #[test]
    fn a_large_group_is_split_once_more() {
        // A ring of thirty families of four is found as a few large groups by one run.
        let mut edges = Vec::new();
        for family in 0..30 {
            edges.extend(clique(family * 4, family * 4 + 4));
            edges.push((family * 4, (family * 4 + 5) % 120, 0.9));
        }
        let groups = clusters(120, &edges);
        assert!(groups.iter().all(|g| g.len() <= TOO_LARGE));
        assert_eq!(groups.iter().map(Vec::len).sum::<usize>(), 120);
        for family in 0..30 {
            let holds = |g: &&Vec<usize>| g.contains(&(family * 4));
            let group = groups.iter().find(holds).unwrap();
            assert!((0..4).all(|i| group.contains(&(family * 4 + i))));
        }
    }
}
